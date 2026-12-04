import { randomUUID } from 'node:crypto';
import { mkdir, open, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { isAbsolute, join } from 'node:path';
import { chooseModel, infer } from './stream.mjs';
import { ProviderError, refresh, signIn, unusableRefresh } from './oauth.mjs';
import { windowsCall, windowsHelper } from './windows.mjs';

const interrupt = new AbortController();
process.on('SIGINT', () => interrupt.abort(new Error('Cancelled by user.')));

async function readOptional(file) {
  try {
    return await readFile(file, 'utf8');
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
}

async function saveProfile(file, profile) {
  const encrypted = await windowsCall('protect', JSON.stringify(profile));
  const temp = `${file}.${randomUUID()}.tmp`;
  try {
    await writeFile(temp, encrypted, { flag: 'wx' });
    await rename(temp, file);
  } finally {
    await rm(temp, { force: true });
  }
}

function speak(voice, text) {
  voice.child.stdin.write(text.replace(/[\p{Cc}]/gu, ' ') + '\n');
}

async function proveTurn(access, model, history, cancellationTest = false) {
  const stop = new AbortController();
  const signal = AbortSignal.any([interrupt.signal, stop.signal, AbortSignal.timeout(120_000)]);
  const voice = windowsHelper('speak');
  const deliberateStop = new Error('Proof cancellation.');
  let pending = '';
  let received = 0;
  const kill = () => voice.child.kill();
  signal.addEventListener('abort', kill, { once: true });
  try {
    const output = await infer(access, model, history, signal, delta => {
      received += delta.length;
      process.stdout.write(delta.replace(/[\p{Cc}]/gu, ' '));
      pending += delta;
      const end = pending.search(/[.!?](?:\s|$)|\n/u);
      if (end >= 0 || pending.length >= 240) {
        const limit = end >= 0 ? end + 1 : 240;
        speak(voice, pending.slice(0, limit));
        pending = pending.slice(limit);
      }
      if (cancellationTest && received >= 80) stop.abort(deliberateStop);
    });
    if (cancellationTest) throw new Error('Cancellation proof ended before the cancellation threshold.');
    if (pending.trim()) speak(voice, pending);
    voice.child.stdin.end();
    await voice.done;
    console.log('\nProof received response.completed and local speech playback finished.');
    return output;
  } catch (error) {
    if (signal.reason === deliberateStop) {
      console.log('\nCancelled the live stream after receiving text and stopped local speech.');
      return;
    }
    throw error;
  } finally {
    signal.removeEventListener('abort', kill);
    kill();
    await voice.done.catch(() => {});
  }
}

async function runProof(mode) {
  const directory = join(process.env.LOCALAPPDATA, 'SANA', 'phase-zero');
  await mkdir(directory, { recursive: true });
  const lockPath = join(directory, 'session.lock');
  const lock = await open(lockPath, 'wx').catch(error => {
    if (error.code === 'EEXIST') throw new Error('Another SANA proof is running or left a session.lock.');
    throw error;
  });
  try {
    const hostFile = join(directory, 'host-id');
    let host = await readOptional(hostFile);
    if (!host) {
      host = `urn:uuid:${randomUUID()}`;
      await writeFile(hostFile, host);
    }
    const credentials = join(directory, 'profile.dpapi');
    const encrypted = await readOptional(credentials);
    let profile = encrypted ? JSON.parse(await windowsCall('unprotect', encrypted)) : null;
    if (!profile || mode === '--reauthorize') {
      profile = await signIn(host, profile, interrupt.signal);
      await saveProfile(credentials, profile);
    }
    if (!profile.scopes.includes('chatgpt.tokens.use.direct') || !profile.refresh) {
      throw new Error('Online reasoning is unavailable. Use --reauthorize to review plan permission.');
    }
    if (mode === '--refresh' || Date.now() + 60_000 >= profile.expiresAt) {
      try {
        profile = await refresh(profile, interrupt.signal);
        await saveProfile(credentials, profile);
        console.log('Renewed the local authorization.');
      } catch (error) {
        if (!unusableRefresh.has(error.code)) throw error;
        await saveProfile(credentials, { client: profile.client, subject: profile.subject, scopes: [] });
        throw new Error(`${error.message} Connection cleared. Run with --reauthorize.`);
      }
    }
    if (!profile.access) throw new Error('Online reasoning is unavailable. Plan permission was removed.');
    try {
      const model = await chooseModel(profile.access, interrupt.signal);
      const history = [{ role: 'user', content: 'What is a reliable mental method for multiplying 18 by 24? Explain it in three short sentences.' }];
      const result = await proveTurn(profile.access, model, history);
      history.push({ role: 'assistant', content: result }, {
        role: 'user', content: 'Now write a numbered, 30-item practice sheet with a short solution for every item.',
      });
      await proveTurn(profile.access, model, history, true);
    } catch (error) {
      if (error.code === 'subscription_sharing_invalid_user') {
        await saveProfile(credentials, { client: profile.client, subject: profile.subject, scopes: [] });
        throw new Error(`${error.message} Connection cleared. Run with --reauthorize.`);
      }
      throw error;
    }
  } finally {
    await lock.close();
    await rm(lockPath, { force: true });
  }
}

async function smokeTest() {
  const input = 'SANA Windows credential protection self-test.';
  const encrypted = await windowsCall('protect', input);
  if (!encrypted || encrypted.includes(input) || await windowsCall('unprotect', encrypted) !== input) {
    throw new Error('Windows credential protection did not round trip.');
  }
  await windowsCall('speak', 'SANA speech test.\n');
  console.log('DPAPI round trip and Windows speech completed. No account or network used.');
}

try {
  const mode = process.argv[2];
  if (process.platform !== 'win32' || !isAbsolute(process.env.LOCALAPPDATA ?? '')) {
    throw new Error('This proof requires a Windows user profile.');
  }
  if (mode === '--self-test') await smokeTest();
  else if ([undefined, '--reauthorize', '--refresh'].includes(mode)) await runProof(mode);
  else throw new Error('Expected --self-test, --reauthorize or --refresh.');
} catch (error) {
  const message = error.constructor === Error || error instanceof ProviderError
    ? error.message
    : 'The operation failed or timed out.';
  console.error(message);
  process.exitCode = 1;
}
