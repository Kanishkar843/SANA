# Local voice pipeline

Voice control starts only after the desktop opt-in. SANA opens the current default Windows input through CPAL/WASAPI, downmixes the samples, and resamples them to 16 kHz. It checks for a default device change every two seconds and retries after an input error. Capture buffers are bounded and memory-only.

The streaming sherpa-onnx keyword spotter detects “Sana”. Silero ends the turn after a speech segment or the eight-second capture limit. When captions are enabled, SANA can publish incremental local hypotheses during longer speech. Final transcription uses Whisper Tiny multilingual, and only the final transcript reaches intent routing. A new wake invalidates an older transcript.

During playback, saying “Sana” can interrupt and start a new turn. Playback frames are excluded from command capture. If SANA has queued speech containing its own wake word, keyword spotting is gated for that playback segment. This is playback-aware gating. Hardware acoustic echo cancellation and open-ended speech interruption remain unverified.

## Speech assets

The app obtains public speech assets directly from the upstream sherpa-onnx GitHub release after the user opts in. No weights are part of the app or checked into Git. The Windows installer script verifies exact download lengths and archive SHA-256 digests, then extracts only the files needed by the pipeline. Remove the models from SANA settings or the app’s local `models` directory to reclaim their disk space.

| Asset | Download bytes | SHA-256 | License and source |
| --- | ---: | --- | --- |
| GigaSpeech English Zipformer keyword spotter (2024-01-01) | 17,626,723 | `f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a` | Apache-2.0 according to the archive model README. [Published KWS model](https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models) |
| Whisper Tiny multilingual, int8 artifacts | 116,204,861 | `c46116994e539aa165266d96b325252728429c12535eb9d8b6a2b10f129e66b1` | MIT for OpenAI Whisper code and weights. Converted assets from sherpa-onnx. [Whisper license](https://github.com/openai/whisper/blob/main/LICENSE) · [ASR assets](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) |
| Silero VAD int8 | 212,860 | `c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20` | MIT. [Silero license](https://github.com/snakers4/silero-vad/blob/master/LICENSE) · [ASR assets](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) |

The total download is 134,044,444 bytes, about 128 MiB. GitHub did not supply a separate digest for the two model archives. Their checksums are from the tested upstream downloads. [sherpa-onnx runtime license](https://github.com/k2-fsa/sherpa-onnx/blob/master/LICENSE)

The optional Tamil accuracy model adds 365,439,124 bytes including tokens and the upstream Apache-2.0 notice. Select it under Recognition language after installation. Keep the regular assets installed for wake detection and voice activity detection. The default recognizer remains Whisper Tiny. [Pinned optional model](https://huggingface.co/csukuangfj/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-int8-2025-11-12/tree/6abf1ece20cd2308bdb7d13cd78ec1c44fa4c094) · [Measured trade-offs](STT_BENCHMARK.md)

## Verification

An offline test replayed the synthetic Windows utterance “Sana, open calculator.” through the same wake and VAD state machine used by the microphone. It observed Wake, Listening, and Transcribing, then decoded “calculator” with the packaged inference runtime. This was one synthetic test. Default wake threshold, real microphone latency, accents, acoustic conditions, and output feedback still need hardware testing.

On Windows build 26300 with Intel Core 7 150U and 16 GiB RAM, one debug run loaded the local models in 14,442 ms, processed wake and VAD in 760 ms, and transcribed in 1,775 ms. These timings are compute-only for the fixture and do not measure device input, real-time end-to-end delay, or speech playback.
