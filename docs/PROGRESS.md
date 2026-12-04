# Progress

## 2026-12-04 · M2 wake evaluation · `sana/m2-wake-evaluation`

- Ran the offline sherpa-onnx benchmark over 30 Windows-generated fixtures. [Results and limits](MODEL_EVALUATION.md).
- Benchmark found a false-activation versus missed-wake trade-off. Background wake remains disabled while the candidate is evaluated further. No private recordings, models, or samples were committed.

## 2026-12-04 · M1 live gate · `sana/m1-phase-zero`

- The registered account completed a real streamed Responses turn using ChatGPT plan authorization. The Windows speech process completed playback. A second live stream was interrupted after text arrived.
- An explicit refresh succeeded. The renewed credential completed the live proof and cancellation again. Confirmed revocation and quota failure paths use mock tests. The live grant was preserved.
- Seven local tests passed, including signed nonce and expiry, refresh rotation, terminal refresh failure, usage limit, and stream validation. [The original M1 Windows CI run passed](https://github.com/Kanishkar843/SANA/actions/runs/47266879621).
- Uses direct Responses over HTTP. The proof does not launch app-server. The commit containing this entry captures the missing-header regression fix.

## 2026-12-04 · M1 proof implementation · `sana/m1-phase-zero`

- Added a Windows proof for documented dynamic registration, DPAPI credential protection, direct streamed Responses, local test speech, and cancellation. The commit containing this entry is the implementation checkpoint.
- Node 22.15.0 and npm 10.9.2 passed the mock stream and callback tests. The Windows self-test completed a DPAPI round trip and local speech.
- Live browser consent and account inference determine whether the gate passes. No application performance measurements at this checkpoint.

## 2026-12-04 · M0 · `sana/m0-foundation`

- Baseline `348d11d4cb7f84b4f5f81b728798ab03aa77f3e8` on a clean `main` checkout. The remote tracked only README.md.
- Feature-branch push access verified by GitHub metadata and Git dry run.
- Added architecture, threat model, authentication gate documentation, and a Windows foundation workflow. The commit containing this entry is the M0 foundation milestone.
- Validation command is `pwsh -NoProfile -File scripts/check-foundation.ps1`. No application performance measurements at M0.
- Published commit `5aeac9769b5f5d04531edfc999f3cc8989dcfab5`. [Windows Actions run passed](https://github.com/Kanishkar843/SANA/actions/runs/47266289364).
