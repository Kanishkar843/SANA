# Local transcription benchmark

Measured 36 synthetic 16 kHz mono clips on Windows with sherpa-onnx 2.0.3, Whisper multilingual Tiny int8, and two CPU threads. Each group has 12 clips. eSpeak NG 1.52.0 generated the audio at two speaking rates. Tanglish clips alternate between English and Tamil within the same utterance. No microphone or private recordings were used.

| Decoder mode | Corpus | Word error rate | Decode p50 | Decode p95 |
| --- | --- | ---: | ---: | ---: |
| Automatic | English | 21.67% | 1,450 ms | 1,907 ms |
| Automatic | Tamil | 147.73% | 2,038 ms | 3,486 ms |
| Automatic | Tanglish | 118.75% | 2,116 ms | 3,257 ms |
| Tamil forced, token cap 12/s | Tamil | 95.45% | 1,023 ms | 1,548 ms |
| Base int8 automatic | English | 6.67% | 1,189 ms | 1,421 ms |
| Base int8 automatic | Tamil | 140.91% | 1,366 ms | 1,984 ms |
| Base int8 automatic | Tanglish | 127.08% | 1,521 ms | 2,286 ms |
| Base int8 Tamil forced, token cap 12/s | Tamil | 90.91% | 1,979 ms | 2,763 ms |

Limiting language candidates to English and Tamil and raising the token cap reduced English WER to 11.67%, while Tamil and Tanglish rose to 195.45% and 177.08%. In automatic mode none of the 12 Tamil clips were identified as Tamil. WER may exceed 100% when the decoder inserts extra words. These runs measure final decoding on synthetic audio. Microphone, live latency, partial stability, and human code-switching remain unverified.

The current Windows speech inventory exposed David and Zira in desktop SAPI, both English (United States). The Windows speech fallback can select a Tamil voice if one is installed and visible to SAPI. Tamil speech playback on this device and mixed-language voice quality remain unverified.

The benchmark runner and fixture generator are in `benchmarks/audio`. The runner accepts a local labeled WAV manifest and can compare Whisper with an Omnilingual CTC model. Keep generated WAVs and results containing private transcripts outside Git.

The Base rows use the same 36 synthetic fixtures and two CPU threads. The encoder and decoder were verified against the official exporter’s LFS SHA-256 values. Base improved English and narrowly improved forced Tamil. Its automatic Tamil and Tanglish error rates remain too high for default use. Runtime can differ across measurements. [Pinned Base export](https://huggingface.co/csukuangfj/sherpa-onnx-whisper-base/tree/bb53ee204431c90d314c1cc08d28d23e5b7927cc).

- [sherpa-onnx Whisper runtime example](https://github.com/k2-fsa/sherpa-onnx/blob/master/rust-api-examples/examples/whisper.rs)
- [sherpa-onnx Omnilingual speech models](https://k2-fsa.github.io/sherpa/onnx/omnilingual-asr/models.html)
- [eSpeak NG upstream](https://github.com/espeak-ng/espeak-ng)
