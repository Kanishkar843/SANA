import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const folder = fileURLToPath(new URL('.', import.meta.url));
const helper = await readFile(new URL('./windows.ps1', import.meta.url), 'utf8');
await build({
  absWorkingDir: folder,
  entryPoints: ['desktop-entry.mjs'],
  outfile: 'dist/sana-online.mjs',
  bundle: true,
  format: 'esm',
  platform: 'node',
  target: 'node22',
  banner: {
    js: "import { createRequire as nodeRequire } from 'node:module'; const require = nodeRequire(import.meta.url);",
  },
  define: { SANA_WINDOWS_HELPER: JSON.stringify(helper) },
});
