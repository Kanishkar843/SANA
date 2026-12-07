# SANA

SANA is a Windows desktop assistant with a reactive orb, local speech processing, and deterministic commands. Enable the microphone in Settings, then say “Sana” followed by a command. Background listening requires its own opt-in. The tray shows microphone state and provides Pause and Quit.

The Phase Zero experiment uses optional Sign in with ChatGPT and an eligible ChatGPT plan over the network. Local commands are designed to work offline. SANA uses no local general-purpose language model or separate OpenAI API key. ChatGPT account history and memories are outside the integration's access.

Try “what time is it,” “calculate 18 times 24,” “open Calculator,” or “find README” after choosing a folder. Local commands, notes, and reminders work offline. An online question requires ChatGPT plan authorization, an enabled connection, and confirmation for that turn. Approved folder search is read-only and returns names from chosen folders.

## Development

Run the repository foundation check from the repository root on Windows:

```powershell
pwsh -NoProfile -File scripts/check-foundation.ps1
```

See [architecture](docs/ARCHITECTURE.md), [privacy](docs/PRIVACY.md), [security](docs/SECURITY.md), [Phase Zero run instructions](docs/AUTH.md), and [milestone status](docs/PROGRESS.md).

### Windows development and release

The desktop uses Node.js 22, npm 10, Tauri 2.13, Rust 1.100.1 with the MSVC target, the Windows C++ Build Tools, and WebView2. Windows PowerShell and an installed system voice provide playback. [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

From `apps/desktop`:

```powershell
npm ci --no-audit --no-fund
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml --locked --features tauri/custom-protocol
```

The executable is at `src-tauri/target/release/sana-desktop.exe`. Closing the window hides it. Use the SANA tray menu to reopen or quit. See [release build instructions](docs/RELEASE.md) for staged resources and the NSIS installer.

Install local speech assets in Settings before enabling the wake listener. The 134,044,444-byte download contains the keyword detector, Whisper speech transcription and Silero voice activity detection. All three run locally. [Asset sizes and checksums](docs/VOICE.md).

Wake accuracy on real devices and Tamil and Tanglish recognition remain under evaluation. A separate experimental Tamil accuracy model can be installed from Settings. Windows voices determine available speech output languages. [Speech benchmark](docs/STT_BENCHMARK.md).
