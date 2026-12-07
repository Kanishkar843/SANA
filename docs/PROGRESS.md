# Progress

## 2026-12-07 · Main-only consolidation and Windows validation

- Verified a full Git bundle and separate uncommitted-work archive before cleanup. Consolidated all original implementation and workstream commits without changing the integration tree. Closed the superseded pull requests after verifying their tips on `origin/main`. Only `main` remains locally and remotely.
- Reproduced the Actions PowerShell exit-status bug and added tests for a clean index, prohibited files, a dummy token, missing repositories, an invalid index, and a staged blob read error. The fix is `b05d182`.
- Verified foundation, desktop, and installer jobs in [manual Windows run 47751058262](https://github.com/Kanishkar843/SANA/actions/runs/47751058262). Also ran 10 native tests, 12 bridge tests, a dependency audit, and install/uninstall against a local unsigned build.
- Added tested Tamil and Tanglish aliases for selected deterministic commands. The original recognizer remains the default while multilingual ASR quality is evaluated. [Speech results](STT_BENCHMARK.md).
- [Run 47752398036](https://github.com/Kanishkar843/SANA/actions/runs/47752398036) passed the installer smoke test on a GitHub Windows runner.
- Added an opt-in local Tamil CTC model after measuring it on the synthetic corpus and 24 licensed public recordings. The native Windows suite passed 13 tests including optional model decoding and extended-path handling. Human Tanglish and live device acceptance remain open.

## 2026-12-04 · Integrated Windows release candidate · `sana/v1-integration`

- Integrated WASAPI capture, local wake/VAD/STT, SQLite commands and data controls, optional ChatGPT and sourced news, plus an x64 NSIS build path. Browser authorization remains separate from the desktop and each online question requires approval.
- Windows release Clippy passed. The integrated Rust suite passed 10 tests, including junction containment and the real synthetic wake-to-STT fixture. The bridge suite passed 12 tests. Safety scan and Windows dependency license metadata checks passed.
- One release-mode run measured 4,955 ms to load the three local models, 236 ms of wake/VAD compute on the fixture, and 471 ms to transcribe its captured command. These are synthetic compute timings. [Wake results](MODEL_EVALUATION.md), [multilingual measurements](STT_BENCHMARK.md).
- The commit containing this entry is the integration checkpoint. Live microphone, production Tamil/Tanglish speech, and clean-device release validation remain open.

## 2026-12-04 · M2 desktop shell · `sana/m2-desktop-shell`

- Built the Tauri 2.13 Windows executable with Rust 1.100.1, Node 22.15.0, npm 10.9.2, and the MSVC toolchain.
- Verified the native window, reactive orb, transition from Speaking to Ready, voice-status dialog, and close-to-tray behaviour on Windows. The greeting uses the installed voice and speaks “Innaiku enna solve panna porom??” once after the UI connects.
- The commit containing this entry is the shell checkpoint. Microphone capture, wake integration, speech recognition, and spoken command execution are still pending.

## 2026-12-04 · M2 wake evaluation · `sana/m2-wake-evaluation`

- Ran the offline sherpa-onnx benchmark over 30 Windows-generated fixtures. [Results and limits](MODEL_EVALUATION.md).
- Benchmark found a false-activation versus missed-wake trade-off. Background wake remains disabled while the candidate is evaluated further. No private recordings, models, or samples were committed.
- Published commit `3449c323b270bb7abbe0772dd882c3a3b9799fa9`. [Windows Actions run passed](https://github.com/Kanishkar843/SANA/actions/runs/47267984591).

## 2026-12-04 · M1 live gate · `sana/m1-phase-zero`

- The registered account completed a real streamed Responses turn using ChatGPT plan authorization. The Windows speech process completed playback. A second live stream was interrupted after text arrived.
- An explicit refresh succeeded. The renewed credential completed the live proof and cancellation again. Confirmed revocation and quota failure paths use mock tests. The live grant was preserved.
- Seven local tests passed, including signed nonce and expiry, refresh rotation, terminal refresh failure, usage limit, and stream validation. [The original M1 Windows CI run passed](https://github.com/Kanishkar843/SANA/actions/runs/47266879621).
- Uses direct Responses over HTTPS. The proof does not launch app-server. Published fix `4d225530d0b22d139f6bfbc07bf7bb7b2593da16`. [Windows Actions run passed](https://github.com/Kanishkar843/SANA/actions/runs/47267364341).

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
