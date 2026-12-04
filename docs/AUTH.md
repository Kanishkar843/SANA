# Authentication

Reviewed 2026-12-04. Phase Zero registers SANA as its own local client. The browser opens an official OpenAI consent page. The listener binds to loopback before launch. The callback checks state, OpenAI verifies PKCE during code exchange, and SANA verifies the signed ID token's issuer, audience, expiry, and nonce. The issued client ID is tied to a stable opaque installation ID. Windows DPAPI protects credentials and refresh rotation under the current user outside the repository.

The live Windows proof passed on the test account. Availability still depends on the account and workspace chosen during each user's sign-in.

The proof requests the direct plan-usage permission, chooses a model from the authorised catalog, and requires `response.completed` for the first text turn. It sends only the fixed proof dialogue, uses `store: false` and `stream: true`, and keeps its two-turn history in memory. The second turn stops after its first 80 characters or the first delta that exceeds that threshold. The proof uses direct HTTP, so refreshed credentials apply to the next request.

Treat declined consent, expired credentials, revocation, entitlement, usage limits, failed streams, and transport failures as distinct outcomes. Collect bounded diagnostics without raw token, callback, or error payloads.

## Run on Windows

Requires Node.js 22, Windows PowerShell, and an installed Windows speech voice. From the repository root, install the locked dependency and run the offline checks:

```powershell
npm --prefix phase-zero ci --ignore-scripts --no-audit --no-fund
npm --prefix phase-zero test
node phase-zero/main.mjs --self-test
```

Run `node phase-zero/main.mjs` to launch the live proof. Review the browser consent before continuing. SANA sends two short proof turns if permitted. ChatGPT plan usage may count against the account's allowance. Ctrl+C stops the proof.

Use `--reauthorize` to revisit consent for the single saved account. Use `--refresh` after a successful sign-in to exercise token renewal before sending the turns. The credential record lives under `%LOCALAPPDATA%\SANA\phase-zero`. If an abrupt process exit leaves a `session.lock`, close any running proof first and remove only that lock before retrying. Manage or disconnect the registration from ChatGPT settings.

- [Official registration](https://developers.openai.com/siwc/token-sharing-open-source/sign-in)
- [Official inference](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)
- [Official error recovery](https://developers.openai.com/siwc/token-sharing-open-source/errors-and-recovery)
- [Optional Codex app-server route](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server)
