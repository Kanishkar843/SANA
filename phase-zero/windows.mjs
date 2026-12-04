import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const script = fileURLToPath(new URL('./windows.ps1', import.meta.url));

export function windowsHelper(mode) {
  const exe = join(process.env.SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
  const modes = ['protect', 'unprotect', 'browser', 'speak'];
  if (!modes.includes(mode)) throw new Error('Unknown Windows helper operation.');
  let command = ['-File', script, mode];
  if (typeof SANA_WINDOWS_HELPER === 'string') {
    const source = `& {\n${SANA_WINDOWS_HELPER}\n} -Mode '${mode}'`;
    command = ['-EncodedCommand', Buffer.from(source, 'utf16le').toString('base64')];
  }
  const child = spawn(exe, ['-NoProfile', '-NonInteractive', ...command], {
    windowsHide: true,
    stdio: ['pipe', 'pipe', 'ignore'],
  });
  child.stdin.on('error', () => child.kill());
  const done = once(child, 'close').then(([code]) => {
    if (code !== 0) throw new Error(`Windows helper failed (${mode}).`);
  }, () => {
    throw new Error(`Could not start the Windows helper (${mode}).`);
  });
  // A speech child can finish before the stream reader is ready to await it.
  done.catch(() => {});
  return { child, done };
}

export async function windowsCall(mode, input) {
  const { child, done } = windowsHelper(mode);
  const chunks = [];
  child.stdout.on('data', chunk => chunks.push(chunk));
  child.stdin.end(input);
  const timer = setTimeout(() => child.kill(), 15_000);
  try {
    await done;
    return Buffer.concat(chunks).toString('utf8');
  } finally {
    clearTimeout(timer);
  }
}
