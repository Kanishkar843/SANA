# Architecture

SANA is a local-first Windows assistant. The current shell uses Tauri, Rust, and TypeScript and renders a blue particle orb in a 2D canvas. Its motion responds to local speech state and stops when the page is hidden or the user selects reduced motion. Permission settings, captions, and tray listener control belong to the voice pipeline milestone. Startup, rendering, and audio performance remain to be measured.

## Voice and intent

The local pipeline is capture → playback-aware preprocessing → keyword spotting and VAD → streaming STT → deterministic routing → tool execution or optional online inference → bounded text and audio queues → local playback. Cancellation propagates across the turn. On barge-in, invalidate stale output and prioritise new speech. Playback-aware gating and echo control are acceptance items. Background audio is held only as needed for local processing.

The state owner publishes booting, auth required, idle, wake listening, activated, listening, transcribing, routing, executing local, thinking online, speaking, interrupted, offline, paused, error, and shutting down states. Rendering observes state without granting permissions. Minimized rendering should suspend. After launch readiness, local TTS greets once and speaks “Innaiku enna solve panna porom??”.

## Execution and persistence

Typed commands cover time/date, arithmetic, allow-listed app launch, approved file search, notes, reminders, settings, and diagnostics. Ambiguity produces a short clarification. SQLite holds settings, history, notes, reminders, and audit events with category-level deletion, export, and retention. A local policy boundary checks canonical containment and approval independently of any remote response.

Phase Zero passed using the direct documented Responses stream with a fixed test question and no tools. The proof remains standalone while the desktop voice pipeline develops. Production would send only necessary SANA history and consented private content. A cited news briefing would use dated credible sources and make cache age and offline status visible.

## Measurements

Record monotonic timestamps from process start through UI and speech readiness, wake, speech start, VAD end, STT partial and final, route, first online token, first TTS audio, and playback end. Report p50, p95, max, and sample count with non-identifying hardware and model metadata. Benchmark cold/warm start, local and online turns, interruption, and English, Tamil, and Tanglish. No measurements exist for this milestone.
