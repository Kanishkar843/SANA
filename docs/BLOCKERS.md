# Blockers

## Default wake threshold

The first evaluated keyword model did not identify a threshold suitable for background listening. With the strictest tested threshold it missed five of twelve synthetic wake clips. Lower thresholds accepted two of eighteen negative clips. A representative opt-in recording set and live device validation are still needed to select a threshold. See [wake evaluation](MODEL_EVALUATION.md).

## Tamil and Tanglish validation

Whisper multilingual Tiny is suitable for initial pipeline testing. Its word error rates on the synthetic Tamil and Tanglish sets are too high for release acceptance. Forcing Tamil improved one run to 95.45% WER. The Windows SAPI voices available on the test PC are English. A better speech model, opt-in speaker testing, and Tamil speech playback validation are required before labeling those languages production-ready. See [measured results](STT_BENCHMARK.md).

## Phase Zero · resolved

The first authorised request failed locally with `OpenAI returned an unexpected inference response type.` A diagnostic retry reported `Unexpected inference response (HTTP 200, missing or invalid).` The parser initially required a content-type header. Allowing an absent header while requiring valid stream events and `response.completed` resolved the failure. The live proof completed, stopped a second stream mid-response, and repeated both checks after token renewal.
