import { randomUUID } from 'node:crypto';
import { mkdir, open, readFile, rename, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { ProviderError, refresh, signIn, unusableRefresh } from './oauth.mjs';
import { windowsCall } from './windows.mjs';

const planScope = 'chatgpt.tokens.use.direct';

export class BridgeError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

export async function readOptional(path) {
  try {
    return await readFile(path, 'utf8');
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    return null;
  }
}

export async function atomicWrite(path, value) {
  const temp = `${path}.${randomUUID()}.tmp`;
  try {
    const file = await open(temp, 'wx');
    try {
      await file.writeFile(value);
      await file.sync();
    } finally {
      await file.close();
    }
    await rename(temp, path);
  } finally {
    await rm(temp, { force: true });
  }
}

export function hasPlan(profile) {
  return profile?.scopes?.includes(planScope) && typeof profile.refresh === 'string' &&
    Boolean(profile.refresh);
}

export class DesktopSession {
  constructor(directory, helper = windowsCall) {
    this.directory = directory;
    this.credentials = join(directory, 'profile.dpapi');
    this.hostFile = join(directory, 'host-id');
    this.lockPath = join(directory, 'session.lock');
    this.helper = helper;
  }

  async read() {
    const encrypted = await readOptional(this.credentials);
    if (!encrypted) return null;
    try {
      const profile = JSON.parse(await this.helper('unprotect', encrypted));
      if (!/^oaiapp_[a-zA-Z0-9_-]+$/u.test(profile?.client) ||
          typeof profile.subject !== 'string' || !Array.isArray(profile.scopes)) {
        throw new Error('Invalid profile.');
      }
      return profile;
    } catch {
      throw new BridgeError('profile_unavailable', 'SANA could not open the local ChatGPT connection.');
    }
  }

  async write(profile) {
    const encrypted = await this.helper('protect', JSON.stringify(profile));
    if (!encrypted) throw new Error('Windows returned an empty credential record.');
    await atomicWrite(this.credentials, encrypted);
  }

  async locked(signal, run) {
    await mkdir(this.directory, { recursive: true });
    let lock;
    for (let attempts = 0; !lock && attempts < 20; attempts++) {
      signal.throwIfAborted();
      try {
        lock = await open(this.lockPath, 'wx');
      } catch (error) {
        if (error.code !== 'EEXIST') throw error;
        await delay(100, undefined, { signal });
      }
    }
    if (!lock) throw new BridgeError('connection_busy', 'Another SANA connection operation is active.');
    try {
      return await run();
    } finally {
      await lock.close();
      await rm(this.lockPath, { force: true });
    }
  }

  async connect(signal, onBrowser) {
    // Set aside the prior profile until the new OAuth result validates.
    const host = await this.locked(signal, async () => {
      const previous = await readOptional(this.hostFile);
      if (previous) {
        if (!/^urn:uuid:[0-9a-f-]{36}$/iu.test(previous)) {
          throw new BridgeError('profile_unavailable', 'SANA could not validate the local installation identifier.');
        }
        return previous;
      }
      const id = `urn:uuid:${randomUUID()}`;
      await atomicWrite(this.hostFile, id);
      return id;
    });
    const prior = await this.read();
    const profile = await signIn(host, prior, signal, onBrowser);
    await this.locked(signal, async () => {
      const current = await this.read();
      if (current?.client !== prior?.client || current?.refresh !== prior?.refresh) {
        throw new BridgeError('connection_changed', 'The connection changed while the browser was open. Try connecting again.');
      }
      await this.write(profile);
    });
    return profile;
  }

  async renew(profile, signal) {
    try {
      const renewed = await refresh(profile, signal);
      await this.write(renewed);
      return renewed;
    } catch (error) {
      if (!unusableRefresh.has(error.code)) throw error;
      await this.clearGrant(profile);
      throw new BridgeError('reauthorize', 'ChatGPT access has expired or been revoked. Reconnect in SANA settings.');
    }
  }

  async active(signal, rejectedAccess) {
    return this.locked(signal, async () => {
      let profile = await this.read();
      if (!hasPlan(profile)) {
        throw new BridgeError('reauthorize', 'Enable ChatGPT plan access in SANA settings first.');
      }
      if (!profile.access || !Number.isFinite(profile.expiresAt) ||
          Date.now() + 60_000 >= profile.expiresAt || profile.access === rejectedAccess) {
        profile = await this.renew(profile, signal);
      }
      if (!hasPlan(profile) || !profile.access) {
        throw new BridgeError('reauthorize', 'ChatGPT plan permission is unavailable. Review it in SANA settings.');
      }
      return profile.access;
    });
  }

  async clearGrant(profile) {
    await this.write({ client: profile.client, subject: profile.subject, scopes: [] });
  }

  async discardRejected(access, signal) {
    await this.locked(signal, async () => {
      const profile = await this.read();
      if (profile?.access === access) await this.clearGrant(profile);
    });
  }
}

export function displayError(error) {
  if (error instanceof BridgeError) return { code: error.code, message: error.message };
  if (error instanceof ProviderError) {
    const messages = {
      subscription_sharing_user_not_eligible: 'ChatGPT plan reasoning is unavailable for this account or workspace.',
      subscription_sharing_usage_limit_exceeded: 'Your ChatGPT plan limit for this app has been reached. Check ChatGPT Settings → Usage.',
      subscription_sharing_usage_unavailable: 'ChatGPT could not check plan usage. Try again later.',
      subscription_sharing_invalid_user: 'ChatGPT access has expired or been revoked. Reconnect in SANA settings.',
      chatpass_v2_scope_not_authorized: 'Review ChatGPT plan permission in SANA settings.',
    };
    return { code: error.code, message: messages[error.code] ?? error.message };
  }
  if (error?.name === 'TimeoutError') return { code: 'timeout', message: 'The operation timed out.' };
  return { code: 'unavailable', message: 'Online reasoning is unavailable.' };
}
