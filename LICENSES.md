# Speech asset licenses

| Asset | Version and provenance | License and use |
| --- | --- | --- |
| sherpa-onnx runtime | 2.0.3, [upstream license](https://github.com/k2-fsa/sherpa-onnx/blob/master/LICENSE) | Apache-2.0. Used for a local keyword benchmark. |
| GigaSpeech Zipformer keyword model | `sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2`, [upstream release](https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models) | The archive's model README states Apache License 2.0. Downloaded from upstream only after user opt-in. SANA does not redistribute these weights. |
| Whisper Tiny multilingual int8 | [sherpa-onnx ASR release](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) | MIT for [OpenAI Whisper](https://github.com/openai/whisper/blob/main/LICENSE). Used only for transcription. |
| Silero VAD int8 | [sherpa-onnx ASR release](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) | [MIT](https://github.com/snakers4/silero-vad/blob/master/LICENSE). Used for voice activity and endpoint detection. |
| Omnilingual CTC 300M int8 | [Pinned sherpa-onnx conversion](https://huggingface.co/csukuangfj/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-int8-2025-11-12/tree/6abf1ece20cd2308bdb7d13cd78ec1c44fa4c094) | Apache-2.0. Optional speech recognition download with the upstream notice. Model SHA-256 `e7c4e54ee4c4c47829cc6667d5d00ed8ea7bef1dcfeef0fce766f77752a2726c`. |
| Node.js Windows x64 | [Node.js 22.23.5](https://nodejs.org/en/blog/release/v22.23.5/) | The runtime license and included third-party notices travel with the installer. Used for the optional online bridge. |

The upstream model archive measured 17,626,723 bytes. Its observed SHA-256 was `f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a`. The release metadata did not publish an independent digest. No weights or audio are distributed with SANA.

See [VOICE.md](docs/VOICE.md) for all speech asset checksums, sizes, and revisions. See the [official Node.js release checksums](https://nodejs.org/dist/v22.23.5/SHASUMS256.txt) for the runtime.
