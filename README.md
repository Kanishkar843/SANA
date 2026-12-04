# SANA

SANA is a Windows desktop assistant project for voice control with local speech processing and deterministic commands. The desktop app is in development.

The Phase Zero experiment uses optional Sign in with ChatGPT and an eligible ChatGPT plan over the network. Local commands are designed to work offline. SANA uses no local general-purpose language model or separate OpenAI API key. ChatGPT account history and memories are outside the integration's access.

Background wake listening will require a separate opt-in. The main window and tray will show listening status and provide Pause and Quit. Filesystem access will be read-only by default and limited to folders the user selects.

## Development

Run the repository foundation check from the repository root on Windows:

```powershell
pwsh -NoProfile -File scripts/check-foundation.ps1
```

See [architecture](docs/ARCHITECTURE.md), [threat model](docs/THREAT_MODEL.md), [Phase Zero run instructions](docs/AUTH.md), and [milestone status](docs/PROGRESS.md).
