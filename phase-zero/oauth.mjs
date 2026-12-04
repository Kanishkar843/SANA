import { createHash, randomBytes, timingSafeEqual } from 'node:crypto';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { createRemoteJWKSet, jwtVerify } from 'jose';
import { windowsCall } from './windows.mjs';

const issuer = 'https://auth.openai.com';
const api = 'https://api.openai.com/v1';
const scope = 'openid profile email offline_access resource.invoke chatgpt.tokens.use.direct';
const callbackPath = '/auth/callback';
const signingKeys = createRemoteJWKSet(new URL('/.well-known/jwks.json', issuer));
const knownCodes = new Set([
  'invalid_grant', 'invalid_client', 'invalid_refresh_token', 'token_expired',
  'refresh_token_expired', 'refresh_token_invalidated', 'refresh_token_reused',
  'subscription_sharing_user_not_eligible', 'subscription_sharing_usage_limit_exceeded',
  'subscription_sharing_usage_unavailable', 'subscription_sharing_unsupported_capability',
  'subscription_sharing_route_not_supported', 'subscription_sharing_invalid_user',
  'chatpass_v2_scope_not_authorized', 'chatpass_v2_invalid_authorization_context',
  'subscription_sharing_user_unavailable',
]);

export class ProviderError extends Error {
  constructor(stage, status, code, requestId) {
    const safeCode = knownCodes.has(code) ? code : 'unclassified';
    const safeId = /^req_[a-z0-9_]{1,128}$/i.test(requestId ?? '') ? ` [${requestId}]` : '';
    super(`${stage} failed (HTTP ${status}, ${safeCode})${safeId}.`);
    this.status = status;
    this.code = safeCode;
  }
}

export async function request(url, options, stage) {
  const response = await fetch(url, { ...options, redirect: 'error' });
  if (response.ok) return response;
  const payload = await response.json().catch(() => null);
  const code = payload?.error?.code ?? payload?.error;
  throw new ProviderError(stage, response.status, code, response.headers.get('x-request-id'));
}

export function parseCallback(params, expectedState, previousClient) {
  for (const name of ['state', 'code', 'error', 'client_id']) {
    if (params.getAll(name).length > 1) throw new Error('Duplicate OAuth callback parameter.');
  }
  const state = Buffer.from(params.get('state') ?? '');
  const expected = Buffer.from(expectedState);
  if (state.length !== expected.length || !timingSafeEqual(state, expected)) {
    throw new Error('OAuth state mismatch.');
  }
  if (params.has('error')) throw new Error('OpenAI consent was denied or could not be completed.');
  const client = params.get('client_id') ?? previousClient;
  const code = params.get('code');
  if (!/^oaiapp_[a-zA-Z0-9_-]+$/.test(client ?? '') || !code ||
      (previousClient && client !== previousClient)) {
    throw new Error('OAuth callback registration is incomplete or changed.');
  }
  return { code, client };
}

async function authorize(hostId, previous, signal, onBrowser) {
  const state = randomBytes(32).toString('base64url');
  const nonce = randomBytes(32).toString('base64url');
  const verifier = randomBytes(48).toString('base64url');
  const server = createServer({ headersTimeout: 5_000, requestTimeout: 10_000 });
  server.listen(0, '127.0.0.1');
  try {
    await once(server, 'listening', { signal });
    const redirect = `http://127.0.0.1:${server.address().port}${callbackPath}`;
    const url = new URL('/api/accounts/authorize', issuer);
    url.search = new URLSearchParams({
      client_id: previous?.client ?? 'dynamic_agent_client',
      ext_agent_host_id: hostId,
      response_type: 'code',
      redirect_uri: redirect,
      scope,
      resource: api,
      state,
      nonce,
      code_challenge_method: 'S256',
      code_challenge: createHash('sha256').update(verifier).digest('base64url'),
      ...(previous ? { prompt: 'consent' } : { agent_name_hint: 'SANA' }),
      ...(previous?.id ? { id_token_hint: previous.id } : {}),
    });
    const deadline = AbortSignal.any([signal, AbortSignal.timeout(300_000)]);
    const callback = once(server, 'oauth-result', { signal: deadline });
    callback.catch(() => {});
    server.on('request', (req, res) => {
      res.setHeader('Cache-Control', 'no-store');
      res.setHeader('Referrer-Policy', 'no-referrer');
      res.setHeader('Connection', 'close');
      if (req.headers.host !== new URL(redirect).host || req.method !== 'GET' ||
          !req.url?.startsWith(callbackPath + '?')) {
        res.writeHead(404).end();
        return;
      }
      try {
        const incoming = new URL(req.url, redirect);
        const result = parseCallback(incoming.searchParams, state, previous?.client);
        res.end('SANA received the callback. You can close this tab.');
        server.emit('oauth-result', { result });
      } catch (error) {
        res.writeHead(400).end('SANA rejected the sign-in callback.');
        if (error.message !== 'OAuth state mismatch.' &&
            error.message !== 'Duplicate OAuth callback parameter.') {
          server.emit('oauth-result', { error });
        }
      }
    });
    await windowsCall('browser', url.href);
    onBrowser();
    const [{ result, error }] = await callback;
    if (error) throw error;
    return { ...result, redirect, nonce, verifier };
  } finally {
    server.close();
    server.closeAllConnections();
  }
}

async function token(fields, signal) {
  const response = await request(`${issuer}/api/accounts/oauth/token`, {
    method: 'POST',
    body: new URLSearchParams({ resource: api, ...fields }),
    signal: AbortSignal.any([signal, AbortSignal.timeout(20_000)]),
  }, 'OAuth exchange');
  return response.json();
}

function updateTokens(profile, payload, requireNewGrant = false) {
  const scopes = payload.scope?.split(/\s+/u) ?? (requireNewGrant ? [] : profile.scopes);
  const permitted = scopes.includes('chatgpt.tokens.use.direct');
  const refresh = payload.refresh_token ?? profile.refresh;
  if (permitted && (!payload.access_token || !refresh || payload.token_type?.toLowerCase() !== 'bearer' ||
      !Number.isFinite(payload.expires_in) || payload.expires_in <= 0)) {
    throw new Error('OpenAI returned an incomplete token set.');
  }
  return {
    ...profile, scopes,
    access: permitted ? payload.access_token : undefined,
    refresh: permitted ? refresh : undefined,
    expiresAt: permitted ? Date.now() + payload.expires_in * 1000 : undefined,
  };
}

export async function checkedIdentity(idToken, flow, previous, keys = signingKeys) {
  const { payload: identity } = await jwtVerify(idToken, keys, {
    issuer, audience: flow.client, algorithms: ['RS256'],
    requiredClaims: ['sub', 'exp', 'iat', 'nonce'], clockTolerance: 5,
  }).catch(() => { throw new Error('Could not verify the OpenAI ID token.'); });
  if (identity.nonce !== flow.nonce || !identity.sub ||
      (previous && previous.subject !== identity.sub)) {
    throw new Error('OAuth identity or nonce mismatch.');
  }
  return identity;
}

export async function signIn(hostId, previous, signal, onBrowser = () => {
  console.log('Continue with ChatGPT in your browser. Review the optional ChatGPT plan permission.');
}) {
  const flow = await authorize(hostId, previous, signal, onBrowser);
  const payload = await token({
    grant_type: 'authorization_code', client_id: flow.client, code: flow.code,
    code_verifier: flow.verifier, redirect_uri: flow.redirect,
  }, signal);
  const identity = await checkedIdentity(payload.id_token, flow, previous);
  return updateTokens({ client: flow.client, subject: identity.sub, id: payload.id_token }, payload, true);
}

export async function refresh(profile, signal) {
  const payload = await token({
    grant_type: 'refresh_token', client_id: profile.client, refresh_token: profile.refresh,
  }, signal);
  return updateTokens(profile, payload);
}

export const unusableRefresh = new Set([
  'invalid_grant', 'invalid_refresh_token', 'token_expired', 'refresh_token_expired',
  'refresh_token_invalidated', 'refresh_token_reused', 'subscription_sharing_invalid_user',
]);
