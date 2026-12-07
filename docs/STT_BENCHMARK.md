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
| Omnilingual CTC 300M int8 | English | 93.33% | 1,454 ms | 1,960 ms |
| Omnilingual CTC 300M int8 | Tamil | 109.09% | 1,531 ms | 2,163 ms |
| Omnilingual CTC 300M int8 | Tanglish | 104.17% | 1,644 ms | 2,343 ms |

Limiting language candidates to English and Tamil and raising the token cap reduced English WER to 11.67%, while Tamil and Tanglish rose to 195.45% and 177.08%. In automatic mode none of the 12 Tamil clips were identified as Tamil. WER may exceed 100% when the decoder inserts extra words. These runs measure final decoding on synthetic audio. Microphone, live latency, partial stability, and human code-switching remain unverified.

The current Windows speech inventory exposed David and Zira in desktop SAPI, both English (United States). The Windows speech fallback can select a Tamil voice if one is installed and visible to SAPI. Tamil speech playback on this device and mixed-language voice quality remain unverified.

The benchmark runner and fixture generator are in `benchmarks/audio`. The runner accepts a local labeled WAV manifest and can compare Whisper with an Omnilingual CTC model. Keep generated WAVs and results containing private transcripts outside Git.

The Base rows use the same 36 synthetic fixtures and two CPU threads. The encoder and decoder were verified against the official exporter’s LFS SHA-256 values. Base improved English and narrowly improved forced Tamil. Its automatic Tamil and Tanglish error rates remain too high for default use. Runtime can differ across measurements. [Pinned Base export](https://huggingface.co/csukuangfj/sherpa-onnx-whisper-base/tree/bb53ee204431c90d314c1cc08d28d23e5b7927cc).

## Public speech validation

Used 12 English and 12 Tamil clips from the FLEURS validation split, limited to one to seven seconds and converted locally to mono PCM at 16 kHz. The references total 168 English words and 101 Tamil words. This sample contains read speech. Tanglish is measured by the separate synthetic set.

| Decoder mode | English WER | Tamil WER | English decode p50 / p95 | Tamil decode p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| Tiny int8 automatic | 13.10% | 135.64% | 1,278 / 1,514 ms | 2,033 / 2,199 ms |
| Base int8 automatic | 11.90% | 95.05% | 2,249 / 2,811 ms | 3,651 / 4,304 ms |
| Base int8 Tamil forced |  | 92.08% |  | 5,092 / 7,141 ms |
| Omnilingual CTC 300M int8 | 17.86% | 46.53% | 4,612 / 5,915 ms | 2,922 / 3,849 ms |

FLEURS validation rows (zero-based) were English 0, 3, 4, 5, 6, 19, 22, 23, 28, 31, 32, 34 and Tamil 5, 15, 16, 30, 35, 49, 55, 73, 74, 78, 83, 86. The project keeps these CC BY 4.0 audio fixtures outside Git. These decode timings omit capture and end-of-speech delay. [FLEURS dataset and license](https://huggingface.co/datasets/google/fleurs/blob/70bb2e84b976b7e960aa89f1c648e09c59f894dd/README.md).

Omnilingual is an experimental, optional setting. It reduced errors on the public Tamil sample. Its English and synthetic Tanglish results and added download size weigh against using it as the default. Live Tamil and Tanglish command accuracy still needs validation with consenting speakers. [Pinned Omnilingual export](https://huggingface.co/csukuangfj/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-int8-2025-11-12/tree/6abf1ece20cd2308bdb7d13cd78ec1c44fa4c094).

- [sherpa-onnx Whisper runtime example](https://github.com/k2-fsa/sherpa-onnx/blob/master/rust-api-examples/examples/whisper.rs)
- [sherpa-onnx Omnilingual speech models](https://k2-fsa.github.io/sherpa/onnx/omnilingual-asr/models.html)
- [eSpeak NG upstream](https://github.com/espeak-ng/espeak-ng)
