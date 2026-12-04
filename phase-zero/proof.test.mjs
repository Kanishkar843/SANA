import assert from 'node:assert/strict';
import { test } from 'node:test';
import { generateKeyPair, SignJWT } from 'jose';
import { checkedIdentity, parseCallback, ProviderError, refresh, unusableRefresh } from './oauth.mjs';
import { infer, readEvents } from './stream.mjs';

function stream(...chunks) {
  const encoder = new TextEncoder();
  return new ReadableStream({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(encoder.encode(chunk));
      controller.close();
    },
  });
}

test('callback validates state before considering grants and binds a saved client', () => {
  const callback = new URLSearchParams('state=test&code=ok&client_id=oaiapp_sana');
  assert.deepEqual(parseCallback(callback, 'test'), { code: 'ok', client: 'oaiapp_sana' });
  assert.throws(() => parseCallback(callback, 'other'), /state mismatch/);
  assert.throws(() => parseCallback(callback, 'test', 'oaiapp_other'), /registration/);
  callback.append('state', 'test');
  assert.throws(() => parseCallback(callback, 'test'), /Duplicate/);
});

test('stream delivers split text events and requires a terminal success', async () => {
  const chunks = [
    'data: {"type":"response.output_text.',
    'delta","delta":"தமிழ்"}\r\n\r\n',
    'data: {"type":"response.completed"}\n\n',
  ];
  const received = [];
  const signal = new AbortController().signal;
  assert.equal(await readEvents(stream(...chunks), signal, text => received.push(text)), 'தமிழ்');
  assert.deepEqual(received, ['தமிழ்']);
  await assert.rejects(readEvents(stream(...chunks.slice(0, 2)), signal, () => {}), /before response.completed/);
});

test('stream cancellation interrupts processing before a buffered terminal event', async () => {
  const controller = new AbortController();
  const body = stream('data: {"type":"response.output_text.delta","delta":"hi"}\n\n' +
    'data: {"type":"response.completed"}\n\n');
  await assert.rejects(readEvents(body, controller.signal, () => controller.abort()), { name: 'AbortError' });
});

test('in-stream usage limit is observable without leaking unknown provider strings', async () => {
  const body = stream('data: {"type":"response.failed","response":{"error":' +
    '{"code":"subscription_sharing_usage_limit_exceeded"}}}\n\n');
  await assert.rejects(readEvents(body, new AbortController().signal, () => {}), {
    code: 'subscription_sharing_usage_limit_exceeded',
  });
  const error = new ProviderError('OAuth', 400, 'opaque-secret', 'credential-like-text');
  assert.doesNotMatch(error.message, /opaque|credential/);
});

test('signed identity binds nonce and rejects an expired ID token', async () => {
  const { privateKey, publicKey } = await generateKeyPair('RS256');
  const flow = { client: 'oaiapp_sana', nonce: 'nonce' };
  const signed = (expiry) => new SignJWT({ nonce: flow.nonce })
    .setProtectedHeader({ alg: 'RS256' })
    .setIssuer('https://auth.openai.com')
    .setAudience(flow.client)
    .setSubject('test-subject')
    .setIssuedAt()
    .setExpirationTime(expiry)
    .sign(privateKey);
  const valid = await signed('5m');
  assert.equal((await checkedIdentity(valid, flow, null, publicKey)).sub, 'test-subject');
  await assert.rejects(checkedIdentity(valid, { ...flow, nonce: 'other' }, null, publicKey), /nonce mismatch/);
  await assert.rejects(checkedIdentity(await signed(1), flow, null, publicKey), /verify/);
});

test('refresh uses the issued client and distinguishes a terminal revoked grant', async t => {
  const profile = {
    client: 'oaiapp_sana', refresh: 'old', scopes: ['chatgpt.tokens.use.direct'],
  };
  const signal = new AbortController().signal;
  t.mock.method(globalThis, 'fetch', async (url, { body }) => {
    assert.equal(url, 'https://auth.openai.com/api/accounts/oauth/token');
    assert.equal(body.get('client_id'), profile.client);
    assert.equal(body.get('refresh_token'), 'old');
    assert.equal(body.get('grant_type'), 'refresh_token');
    return Response.json({ access_token: 'new', refresh_token: 'rotated', token_type: 'Bearer', expires_in: 60 });
  });
  const renewed = await refresh(profile, signal);
  assert.equal(renewed.refresh, 'rotated');
  assert.equal(renewed.access, 'new');
  t.mock.restoreAll();
  t.mock.method(globalThis, 'fetch', async () => Response.json({ error: 'invalid_grant' }, { status: 400 }));
  await assert.rejects(refresh(profile, signal), error => unusableRefresh.has(error.code));
});

test('a stream with no content-type still requires valid Responses events', async t => {
  t.mock.method(globalThis, 'fetch', async (_url, options) => {
    const payload = JSON.parse(options.body);
    assert.equal(payload.stream, true);
    assert.equal(payload.store, false);
    return new Response(stream(
      'data: {"type":"response.output_text.delta","delta":"hello"}\n\n',
      'data: {"type":"response.completed"}\n\n',
    ));
  });
  const result = await infer('fixture', 'fixture', [], new AbortController().signal, () => {});
  assert.equal(result, 'hello');
});
