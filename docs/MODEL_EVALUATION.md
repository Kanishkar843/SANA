# Speech model evaluation

## Wake word · 2026-12-04

Evaluated the official [sherpa-onnx English GigaSpeech Zipformer candidate](https://k2-fsa.github.io/sherpa/onnx/kws/pretrained_models/#sherpa-onnx-kws-zipformer-gigaspeech-3-3m-2024-01-01-english) with int8 encoder, decoder, and joiner. Windows generated 30 clean synthetic clips at three speech rates. Twelve say “Sana” and 18 contain unrelated phrases or similar sounds. No microphone was used. The benchmark feeds 100 ms chunks and includes up to 500 ms of trailing silence.

| Trigger threshold | False positives / 18 | False negatives / 12 | Compute p50 / p95 / max per clip | Median detection from clip start |
| ---: | ---: | ---: | --- | ---: |
| 0.15 | 2 | 1 | 375 / 811 / 900 ms | 1,200 ms |
| 0.25 | 2 | 2 | 249 / 505 / 768 ms | 1,200 ms |
| 0.40 | 0 | 5 | 248 / 387 / 454 ms | 1,200 ms |

Model initialization took 6.4–7.4 seconds across the three runs. Environment was Windows build 26300, Intel Core 7 150U, 16 GiB RAM, Python 3.13.2, and sherpa-onnx 2.0.3 with one CPU thread. Compute timings include Python and decoding. The detection column measures audio position in the synthetic clip. This is one small synthetic corpus. None of the measured thresholds is ready to enable by default. Microphone, noise, accents, and device latency remain unmeasured.

The corpus generator and WAV evaluator are under `benchmarks/audio`. The evaluator accepts a local JSON array with `file` paths relative to the manifest and boolean `wake` labels. Input WAVs must be mono 16 kHz 16-bit PCM. Keep recordings and model files outside Git. Model provenance and checksum are in [LICENSES.md](../LICENSES.md).
