# SANA

SANA is a Windows desktop assistant project for voice control with local speech processing and deterministic commands. The current desktop shell has a reactive orb, tray controls, and a local launch greeting. Microphone capture and spoken commands are still in development.

The Phase Zero experiment uses optional Sign in with ChatGPT and an eligible ChatGPT plan over the network. Local commands are designed to work offline. SANA uses no local general-purpose language model or separate OpenAI API key. ChatGPT account history and memories are outside the integration's access.

Background wake listening will require a separate opt-in. The main window and tray will show listening status and provide Pause and Quit. Filesystem access will be read-only by default and limited to folders the user selects.

## Development

Run the repository foundation check from the repository root on Windows:

```powershell
pwsh -NoProfile -File scripts/check-foundation.ps1
```

See [architecture](docs/ARCHITECTURE.md), [threat model](docs/THREAT_MODEL.md), [Phase Zero run instructions](docs/AUTH.md), and [milestone status](docs/PROGRESS.md).

### Windows desktop shell

The shell uses Node.js 22, npm 10, Tauri 2.13, Rust 1.100.1 with the MSVC target, the Windows C++ Build Tools, and WebView2. Windows PowerShell and an installed system voice provide test speech. [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

From `apps/desktop`:

```powershell
npm ci --no-audit --no-fund
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml --locked --features tauri/custom-protocol
```

The executable is at `src-tauri/target/release/sana-desktop.exe`. Closing the window hides it. Use the SANA tray menu to reopen or quit. The shell does not request microphone permissions, connect to OpenAI, or download speech models.
