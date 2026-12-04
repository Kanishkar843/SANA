# Windows latency

The application reports up to the most recent 64 observations per event in Settings → Diagnostics. Turn offsets start at wake detection and use a monotonic clock. Diagnostics can report speech start, VAD end, first STT partial when captions are enabled, final transcript, local route completion, first online token, text ready for speech, and speech completion. The interface-ready measurement starts when the desktop runtime opens. No transcript, device name, or machine identifier is collected in this report.

The synthetic keyword benchmark, native synthetic speech test, and offline transcription benchmark provide compute measurements. Live microphone startup, first audible sample, actual interruption latency, and cold/warm system-level Windows benchmarks are pending. [Wake evaluation](MODEL_EVALUATION.md), [native voice](VOICE.md), [multilingual STT](STT_BENCHMARK.md).
