# Authentication

Reviewed 2026-12-04. Phase Zero will register SANA as its own local client. The browser opens an official OpenAI consent page. The listener binds to loopback before launch and validates state, PKCE and the signed ID token's issuer, audience, expiry, and nonce. The issued client ID is tied to a stable opaque installation ID. Credentials and refresh rotation use Windows user-bound protection outside the repository.

The direct Responses route is the smallest documented test. Request the direct plan-usage permission, choose a model from the authorised catalog, and require `response.completed` for a real text turn. Use `store: false`, `stream: true`, and local SANA-owned history. A separate turn verifies that stopping the stream also stops local speech. The direct proof uses no app-server process, so its credential refresh applies to the next HTTP request.

Treat declined consent, expired credentials, revocation, entitlement, usage limits, failed streams, and transport failures as distinct outcomes. Collect bounded diagnostics without raw token, callback, or error payloads.

- [Official registration](https://developers.openai.com/siwc/token-sharing-open-source/sign-in)
- [Official inference](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)
- [Official error recovery](https://developers.openai.com/siwc/token-sharing-open-source/errors-and-recovery)
- [Optional Codex app-server route](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server)
