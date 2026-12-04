# Windows release candidate

The Windows x64 build uses Tauri NSIS per-user installation. Bundled resources include the checksum-verified Node.js runtime and the optional ChatGPT bridge. Models are downloaded separately after consent and can be removed in Settings. The installer is unsigned.

From the repository root, with the Windows C++ MSVC Rust toolchain, Node.js and WebView2 available:

```powershell
pwsh -NoProfile -File scripts/stage-windows-release.ps1 -WithOnline
```

Then from `apps/desktop`:

```powershell
npm ci --no-audit --no-fund
node node_modules/@tauri-apps/cli/tauri.js build --bundles nsis -- --locked
```

The setup executable appears under `apps/desktop/src-tauri/target/release/bundle/nsis`. The Windows workflow also exposes a manual installer build. Release acceptance includes clean-machine setup and uninstall, live opt-in microphone and wake testing, English/Tamil/Tanglish speech evaluation, and multi-device interruption and latency measurements. [Outstanding validation](BLOCKERS.md).

Use Windows Installed apps to uninstall. Use SANA Settings to remove downloaded speech assets and clear local records. Manage ChatGPT plan access in [ChatGPT Usage settings](https://chatgpt.com/settings/usage).
