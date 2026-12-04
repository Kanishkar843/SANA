# Threat model

Trust the installed app and OS policy boundary. Treat microphone transcripts, provider output, files, news, and MCP responses as untrusted input. These controls describe the implementation target.

| Threat | Control and verification |
| --- | --- |
| Prompt injection | Treat retrieved text as data. Validate proposed tool calls independently. Test an instruction embedded in a document. |
| OAuth interception or credential leak | Use browser consent, loopback PKCE, state and signed nonce checks, Windows user-bound protection, and allow-listed diagnostics. Test mismatched callbacks and redacted errors. |
| Path escape or file damage | Default to read-only approved roots. Validate opened paths on Windows, including junctions and reparse points. Deny credential stores. Explicitly confirm destructive operations. |
| False activation or playback echo | Require listener opt-in, show listening state, provide pause and sensitivity controls, and avoid background retention. Test feedback and barge-in with local fixtures. |
| Malicious MCP or dependency | Keep MCP opt-in and scoped. Pin dependencies, use bounded responses and timeouts, and review licenses and provenance. |
| Public repository exposure | Exclude local state, models, and private recordings. Use secret scanning and keep raw provider payloads out of diagnostics and Actions. |
| Unintended external action | Require explicit approval for uploads, sharing, external sends, installs, or privilege elevation. Use a fixed test prompt and disable tools in Phase Zero. |
