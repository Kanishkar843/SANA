# SANA security

## Report a vulnerability

Use GitHub's private vulnerability reporting for this repository if the **Report a vulnerability** button is available. If it is unavailable, contact the repository owner privately to agree on a reporting channel. Include the SANA build or commit, Windows version, what happened, and a minimal reproduction with synthetic data. Remove tokens, personal paths, recordings, and account identifiers from the report. [Repository security page](https://github.com/Kanishkar843/SANA/security).

## Application boundaries

- Microphone access is opt-in. The app exposes its listening state and can pause or quit from the tray. Audio buffers and pending playback are discarded when capture is cancelled.
- Sign in with ChatGPT uses a browser consent flow, a loopback callback, PKCE, and validation of state and the signed ID token. Windows DPAPI protects the credential record for the current user. Source control, diagnostics, and exports exclude OAuth credentials.
- Approved folders are canonical local paths selected through a native picker. Search is read-only, traverses only approved roots, limits its work, and skips hidden, sensitive, and reparse-point entries, including junctions. It searches names only. The launch allow-list covers built-in Windows apps.
- Local actions come from the deterministic command router. Online Responses output, headline text, and local filenames are treated as data. They cannot grant permissions or dispatch commands. The app has no general shell, hosted tools, or MCP execution surface.
- A separate consent prompt gates each online question. The public OpenAI Responses endpoint receives the selected text and bounded prior approved conversation. News and optional speech downloads use configured sources. Routine file writes are limited to app-owned data and explicitly chosen exports.

Windows account access is part of SANA's trust boundary. A process already running as the same Windows user may access app-owned files or act with that user's privileges. Use Windows sign-in and device protection appropriate for the files and notes you keep.

## Repository checks

From the repository root, run this after staging and before committing:

```powershell
pwsh -NoProfile -File scripts/check-tracked-safety.ps1
```

The scan checks the Git index for known credential formats, inline token values, local data, audio, model binaries, and built executables. It reports rule names only. It cannot detect every secret or inspect older commits. Keep private fixtures outside Git and rotate any credentials that have been committed.
