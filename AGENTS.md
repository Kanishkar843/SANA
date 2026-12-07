# SANA development

- Work directly on `main`. Fetch and fast-forward from `origin/main` before integrating changes. Preserve commit history and use ordinary pushes.
- Run the relevant local checks before pushing. Keep microphone access and online reasoning opt-in. Confirm each online turn before sending text to OpenAI.
- Keep wake detection, speech recognition and speech playback local. Use the official ChatGPT plan authorization flow for online reasoning.
- Keep tokens, recordings, model files and build artifacts outside Git. Label release builds according to measured acceptance results.
