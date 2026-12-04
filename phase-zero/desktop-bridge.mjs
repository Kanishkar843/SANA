import { isAbsolute, join } from 'node:path';
import { StringDecoder } from 'node:string_decoder';
import { BridgeError, DesktopSession, displayError, hasPlan } from './desktop-session.mjs';
import { news } from './desktop-news.mjs';
import { chooseModel, infer } from './stream.mjs';

const requestLimit = 65_536;
const instructions = 'You are SANA, a Windows voice assistant. Respond in the language the user used, ' +
  'including Tamil or mixed Tamil and English. Use plain spoken sentences and stay concise. ' +
  'Keep responses appropriate for a general audience that includes teenagers. You have no local tools ' +
  'in this turn. Never claim to have accessed files, listened to audio, or taken actions.';

export function parseTurn(value) {
  if (!value || typeof value.message !== 'string' || !Array.isArray(value.history) ||
      value.history.length > 12 || value.message.length > 1_600 || !value.message.trim()) {
    throw new BridgeError('invalid_input', 'Use a short request and at most twelve prior turns.');
  }
  const history = value.history.map(item => {
    if (!item || !['user', 'assistant'].includes(item.role) || typeof item.content !== 'string' ||
        !item.content.trim() || item.content.length > 2_500) {
      throw new BridgeError('invalid_input', 'Conversation context exceeded the supported text limits.');
    }
    return { role: item.role, content: item.content };
  });
  history.push({ role: 'user', content: value.message.trim() });
  return history;
}

export async function respond(session, history, signal, emit, { modelFor = chooseModel, send = infer } = {}) {
  let access = await session.active(signal);
  let delivered = false;
  const run = async () => {
    const model = await modelFor(access, signal);
    emit('model', { slug: model });
    await send(access, model, history, signal, text => {
      delivered = true;
      emit('delta', { text });
    }, { instructions });
  };
  try {
    try {
      await run();
    } catch (error) {
      if (delivered || error.status !== 401 || error.code === 'subscription_sharing_invalid_user') throw error;
      access = await session.active(signal, access);
      await run();
    }
  } catch (error) {
    if (error.code === 'subscription_sharing_invalid_user') await session.discardRejected(access, signal);
    throw error;
  }
  emit('completed');
}

function emit(type, payload = {}) {
  process.stdout.write(`${JSON.stringify({ type, ...payload })}\n`);
}

function attachInput(cancel, deadline) {
  const decoder = new StringDecoder('utf8');
  let pending = '';
  let count = 0;
  let received = false;
  let resolve;
  let reject;
  const first = new Promise((success, failure) => { resolve = success; reject = failure; });
  const abortInput = () => reject(deadline.reason);
  deadline.addEventListener('abort', abortInput, { once: true });
  const consume = line => {
    try {
      const parsed = JSON.parse(line);
      if (received) {
        if (parsed?.cancel === true) cancel.abort('cancelled');
      } else {
        received = true;
        resolve(parsed);
      }
    } catch {
      if (!received) reject(new BridgeError('invalid_input', 'Expected one JSON line on standard input.'));
    }
  };
  const receive = chunk => {
    count += chunk.length;
    if (count > requestLimit) {
      reject(new BridgeError('invalid_input', 'Online request exceeded its size limit.'));
      if (received) cancel.abort('cancelled');
      stop();
      return;
    }
    pending += decoder.write(chunk);
    let newline;
    while ((newline = pending.indexOf('\n')) !== -1) {
      consume(pending.slice(0, newline));
      pending = pending.slice(newline + 1);
    }
  };
  const end = () => {
    pending += decoder.end();
    if (pending.trim()) consume(pending);
    if (!received) reject(new BridgeError('invalid_input', 'Expected an online request on standard input.'));
  };
  function stop() {
    deadline.removeEventListener('abort', abortInput);
    process.stdin.off('data', receive);
    process.stdin.off('end', end);
    process.stdin.pause();
  }
  process.stdin.on('data', receive);
  process.stdin.once('end', end);
  return { first, stop };
}

export async function main(mode = process.argv[2]) {
  const cancel = new AbortController();
  const onInterrupt = () => cancel.abort('cancelled');
  process.on('SIGINT', onInterrupt);
  process.on('SIGTERM', onInterrupt);
  try {
    if (process.platform !== 'win32' || !isAbsolute(process.env.LOCALAPPDATA ?? '')) {
      throw new BridgeError('unsupported_platform', 'The SANA bridge requires a Windows user profile.');
    }
    const root = join(process.env.LOCALAPPDATA, 'SANA');
    const session = new DesktopSession(join(root, 'phase-zero'));
    if (mode === 'status' || mode === 'connect') {
      const profile = mode === 'status' ? await session.read() :
        await session.connect(cancel.signal, () => emit('browser'));
      emit('status', { connected: Boolean(profile), planEnabled: Boolean(hasPlan(profile)) });
      return;
    }
    if (mode === 'respond') {
      const deadline = AbortSignal.any([cancel.signal, AbortSignal.timeout(110_000)]);
      const input = attachInput(cancel, deadline);
      try {
        const value = await input.first;
        await respond(session, parseTurn(value), deadline, emit);
      } finally {
        input.stop();
      }
      return;
    }
    if (mode === 'news') {
      emit('news', await news(join(root, 'desktop', 'news.json'), cancel.signal));
      return;
    }
    throw new BridgeError('invalid_mode', 'Expected status, connect, respond, or news.');
  } catch (error) {
    if (cancel.signal.aborted) emit('error', { code: 'cancelled', message: 'Cancelled.' });
    else emit('error', displayError(error));
    process.exitCode = 1;
  } finally {
    process.off('SIGINT', onInterrupt);
    process.off('SIGTERM', onInterrupt);
  }
}
