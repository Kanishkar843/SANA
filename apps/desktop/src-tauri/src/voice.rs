//! Opt-in WASAPI capture and offline keyword, endpoint, and transcription models.
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, DeviceId, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig,
};
use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, LinearResampler, OfflineOmnilingualAsrCtcModelConfig,
    OfflineRecognizer, OfflineRecognizerConfig, OfflineWhisperModelConfig, OnlineStream,
    SileroVadModelConfig, VadModelConfig, VoiceActivityDetector,
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const SAMPLE_RATE: i32 = 16_000;
const NATIVE_FRAME: usize = 480;
const VAD_FRAME: usize = 512;
const PREROLL: usize = 24; // 768 ms for commands spoken directly after the wake word.
const MAX_COMMAND: Duration = Duration::from_secs(8);
const ENDPOINT: Duration = Duration::from_millis(390);
const KWS: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01";
const WHISPER: &str = "sherpa-onnx-whisper-tiny";
const SILERO: &str = "silero_vad.int8.onnx";
const OMNI_MODEL: &str = "omni-asr-int8.onnx";
const OMNI_TOKENS: &str = "omni-asr-tokens.txt";
const KWS_ENCODER: &str = "encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx";
const KWS_DECODER: &str = "decoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx";
const KWS_JOINER: &str = "joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx";

#[derive(Debug)]
pub enum VoiceEvent {
    Loading,
    Armed,
    Wake,
    Listening,
    Transcribing,
    Partial(String),
    Transcript(String),
    PlaybackCancelled,
    Recovering(String),
    Busy,
    Error(String),
}

pub struct VoiceConfig {
    pub models: PathBuf,
    pub wake_threshold: f32,
    pub language: &'static str,
}

#[derive(Default)]
struct ControlState {
    stopped: AtomicBool,
    playing: AtomicBool,
    playback_has_wake_word: AtomicBool,
    partials: AtomicBool,
    generation: AtomicU64,
    finalizing: AtomicU64,
}

pub struct VoiceControl(Arc<ControlState>);

impl VoiceControl {
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }

    pub fn set_playing(&self, playing: bool) {
        self.0.playing.store(playing, Ordering::Release);
    }

    pub fn set_playback_has_wake_word(&self, contains_wake_word: bool) {
        self.0
            .playback_has_wake_word
            .store(contains_wake_word, Ordering::Release);
    }

    pub fn set_partials(&self, enabled: bool) {
        self.0.partials.store(enabled, Ordering::Release);
    }
}

impl Drop for VoiceControl {
    fn drop(&mut self) {
        self.stop();
    }
}

fn installed(models: &Path, kind: &str, files: &[&str]) -> bool {
    files
        .iter()
        .all(|file| models.join(kind).join(file).is_file())
}

pub fn models_ready(models: &Path) -> bool {
    installed(
        models,
        KWS,
        &[KWS_ENCODER, KWS_DECODER, KWS_JOINER, "tokens.txt"],
    ) && installed(
        models,
        WHISPER,
        &[
            "tiny-encoder.int8.onnx",
            "tiny-decoder.int8.onnx",
            "tiny-tokens.txt",
        ],
    ) && models.join(SILERO).is_file()
}

pub fn omnilingual_ready(models: &Path) -> bool {
    std::fs::metadata(models.join(OMNI_MODEL))
        .is_ok_and(|file| file.is_file() && file.len() == 365_352_120)
        && std::fs::metadata(models.join(OMNI_TOKENS))
            .is_ok_and(|file| file.is_file() && file.len() == 86_423)
}

fn model_path(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "The speech model path is not valid Unicode.".into())
}

pub fn start(config: VoiceConfig, events: Sender<VoiceEvent>) -> Result<VoiceControl, String> {
    if !models_ready(&config.models) {
        return Err(
            "Install the local wake, voice activity, and Whisper speech assets first.".into(),
        );
    }
    if !(0.1..=0.95).contains(&config.wake_threshold) {
        return Err("Wake threshold must be between 0.10 and 0.95.".into());
    }
    if config.language == "omni" && !omnilingual_ready(&config.models) {
        return Err("Install the optional Tamil accuracy model first.".into());
    }
    let control = Arc::new(ControlState::default());
    let worker = Arc::clone(&control);
    thread::Builder::new()
        .name("sana-microphone".into())
        .spawn(move || {
            let _ = events.send(VoiceEvent::Loading);
            if let Err(error) = run(config, &events, &worker) {
                if !worker.stopped.load(Ordering::Acquire) {
                    let _ = events.send(VoiceEvent::Error(error));
                }
            }
        })
        .map_err(|_| "Could not start the Windows audio worker.".to_owned())?;
    Ok(VoiceControl(control))
}

fn create_keyword(config: &VoiceConfig) -> Result<KeywordSpotter, String> {
    let path = config.models.join(KWS);
    let mut kws = KeywordSpotterConfig {
        keywords_threshold: config.wake_threshold,
        keywords_buf: Some("▁S AN A @Sana".into()),
        ..Default::default()
    };
    kws.model_config.transducer.encoder = Some(model_path(&path.join(KWS_ENCODER))?);
    kws.model_config.transducer.decoder = Some(model_path(&path.join(KWS_DECODER))?);
    kws.model_config.transducer.joiner = Some(model_path(&path.join(KWS_JOINER))?);
    kws.model_config.tokens = Some(model_path(&path.join("tokens.txt"))?);
    kws.model_config.provider = Some("cpu".into());
    kws.model_config.num_threads = 1;
    KeywordSpotter::create(&kws)
        .ok_or_else(|| "Could not load the local Sana keyword model.".into())
}

fn create_vad(models: &Path) -> Result<VoiceActivityDetector, String> {
    let vad = VadModelConfig {
        silero_vad: SileroVadModelConfig {
            model: Some(model_path(&models.join(SILERO))?),
            threshold: 0.5,
            min_silence_duration: ENDPOINT.as_secs_f32(),
            min_speech_duration: 0.12,
            max_speech_duration: MAX_COMMAND.as_secs_f32(),
            window_size: VAD_FRAME as i32,
        },
        sample_rate: SAMPLE_RATE,
        num_threads: 1,
        provider: Some("cpu".into()),
        ..Default::default()
    };
    VoiceActivityDetector::create(&vad, MAX_COMMAND.as_secs_f32() + 3.0)
        .ok_or_else(|| "Could not load the local voice activity model.".into())
}

fn create_recognizer(settings: &VoiceConfig) -> Result<OfflineRecognizer, String> {
    let mut config = OfflineRecognizerConfig::default();
    if settings.language == "omni" {
        config.model_config.omnilingual = OfflineOmnilingualAsrCtcModelConfig {
            model: Some(model_path(&settings.models.join(OMNI_MODEL))?),
        };
        config.model_config.tokens = Some(model_path(&settings.models.join(OMNI_TOKENS))?);
    } else {
        let path = settings.models.join(WHISPER);
        config.model_config.whisper = OfflineWhisperModelConfig {
            encoder: Some(model_path(&path.join("tiny-encoder.int8.onnx"))?),
            decoder: Some(model_path(&path.join("tiny-decoder.int8.onnx"))?),
            task: Some("transcribe".into()),
            language: matches!(settings.language, "en" | "ta")
                .then(|| settings.language.to_owned()),
            ..Default::default()
        };
        config.model_config.tokens = Some(model_path(&path.join("tiny-tokens.txt"))?);
    }
    config.model_config.provider = Some("cpu".into());
    config.model_config.num_threads = 2;
    OfflineRecognizer::create(&config)
        .ok_or_else(|| "Could not load the selected local speech recognizer.".into())
}

fn recognize(recognizer: &OfflineRecognizer, samples: &[f32], language: &str) -> String {
    let stream = recognizer.create_stream();
    if language == "ta" {
        stream.set_option("max_tokens_per_second", "12");
    }
    stream.accept_waveform(SAMPLE_RATE, samples);
    recognizer.decode(&stream);
    stream
        .get_result()
        .map_or_else(String::new, |result| result.text)
}

fn command_text(text: &str) -> &str {
    let text = text.trim();
    for wake in ["Sana", "சனா", "சானா"] {
        if let Some((head, rest)) = text.split_at_checked(wake.len()) {
            if head.eq_ignore_ascii_case(wake)
                && rest
                    .chars()
                    .next()
                    .is_none_or(|c| c.is_whitespace() || c.is_ascii_punctuation())
            {
                return rest
                    .trim_start_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation());
            }
        }
    }
    text
}

struct CommandAudio {
    generation: u64,
    samples: Vec<f32>,
}

fn run(
    config: VoiceConfig,
    events: &Sender<VoiceEvent>,
    control: &Arc<ControlState>,
) -> Result<(), String> {
    let keyword = create_keyword(&config)?;
    let vad = create_vad(&config.models)?;
    let recognizer = create_recognizer(&config)?;
    let language = config.language;
    let (send, work) = mpsc::sync_channel::<CommandAudio>(1);
    let latest_partial = Arc::new(Mutex::<Option<CommandAudio>>::new(None));
    let asr_partial = Arc::clone(&latest_partial);
    let asr_events = events.clone();
    let asr_control = Arc::clone(control);
    thread::Builder::new()
        .name("sana-transcription".into())
        .spawn(move || loop {
            let (audio, partial) = match work.recv_timeout(Duration::from_millis(60)) {
                Ok(audio) => (audio, false),
                Err(RecvTimeoutError::Timeout) => {
                    let Some(audio) = asr_partial.lock().ok().and_then(|mut slot| slot.take())
                    else {
                        continue;
                    };
                    (audio, true)
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let current = || {
                !asr_control.stopped.load(Ordering::Acquire)
                    && asr_control.generation.load(Ordering::Acquire) == audio.generation
                    && (!partial
                        || (asr_control.partials.load(Ordering::Acquire)
                            && asr_control.finalizing.load(Ordering::Acquire) != audio.generation))
            };
            if !current() {
                continue;
            }
            let transcript = recognize(&recognizer, &audio.samples, language);
            if current() {
                let text = command_text(&transcript).to_owned();
                if partial {
                    if !text.is_empty() {
                        let _ = asr_events.send(VoiceEvent::Partial(text));
                    }
                } else {
                    let _ = asr_events.send(VoiceEvent::Transcript(text));
                }
            }
        })
        .map_err(|_| "Could not start the speech recognition worker.".to_owned())?;

    let host = cpal::default_host();
    let mut last_error = None;
    while !control.stopped.load(Ordering::Acquire) {
        let opened = host
            .default_input_device()
            .ok_or_else(|| {
                "No default microphone is available. Connect one to start voice control.".to_owned()
            })
            .and_then(Microphone::open);
        let end = match opened {
            Ok(microphone) => {
                last_error = None;
                let _ = events.send(VoiceEvent::Armed);
                let mut capture =
                    Capture::new(&keyword, &vad, &send, &latest_partial, events, control);
                capture.listen(microphone, &host)
            }
            Err(error) => Err(error),
        };
        if let Err(error) = end {
            if last_error.as_ref() != Some(&error) {
                last_error = Some(error.clone());
                let _ = events.send(VoiceEvent::Recovering(error));
            }
            for _ in 0..20 {
                if control.stopped.load(Ordering::Acquire) {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    Ok(())
}

struct Microphone {
    _stream: Stream,
    id: Option<DeviceId>,
    frames: Receiver<[f32; NATIVE_FRAME]>,
    resampler: LinearResampler,
    lost: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

impl Microphone {
    fn open(device: Device) -> Result<Self, String> {
        let input = device
            .default_input_config()
            .map_err(|_| "The microphone format could not be determined.")?;
        let config = input.config();
        let resampler = LinearResampler::create(config.sample_rate as i32, SAMPLE_RATE)
            .ok_or("Could not initialize microphone sample-rate conversion.")?;
        let (send, frames) = mpsc::sync_channel(64);
        let lost = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let id = device.id().ok();
        let stream = match input.sample_format() {
            SampleFormat::F32 => input_stream::<f32>(
                &device,
                &config,
                send,
                Arc::clone(&lost),
                Arc::clone(&failed),
            ),
            SampleFormat::I16 => input_stream::<i16>(
                &device,
                &config,
                send,
                Arc::clone(&lost),
                Arc::clone(&failed),
            ),
            SampleFormat::I32 => input_stream::<i32>(
                &device,
                &config,
                send,
                Arc::clone(&lost),
                Arc::clone(&failed),
            ),
            SampleFormat::U16 => input_stream::<u16>(
                &device,
                &config,
                send,
                Arc::clone(&lost),
                Arc::clone(&failed),
            ),
            _ => return Err("The default microphone sample format is unsupported.".into()),
        }?;
        stream
            .play()
            .map_err(|_| "Windows could not start microphone capture. Check device access.")?;
        Ok(Self {
            _stream: stream,
            id,
            frames,
            resampler,
            lost,
            failed,
        })
    }
}

fn input_stream<T: Sample + SizedSample>(
    device: &Device,
    config: &StreamConfig,
    audio: SyncSender<[f32; NATIVE_FRAME]>,
    lost: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    if channels == 0 {
        return Err("The microphone has no input channels.".into());
    }
    let mut mono = [0.0; NATIVE_FRAME];
    let mut cursor = 0;
    device
        .build_input_stream(
            config,
            move |samples: &[T], _| {
                for sample in samples.chunks_exact(channels) {
                    mono[cursor] =
                        sample.iter().copied().map(f32::from_sample).sum::<f32>() / channels as f32;
                    cursor += 1;
                    if cursor == mono.len() {
                        if audio.try_send(mono).is_err() {
                            lost.store(true, Ordering::Release);
                        }
                        cursor = 0;
                    }
                }
            },
            move |_| {
                failed.store(true, Ordering::Release);
            },
            None,
        )
        .map_err(|_| "Windows could not open microphone capture. Check device access.".into())
}

struct Capture<'a> {
    keyword: &'a KeywordSpotter,
    keyword_stream: OnlineStream,
    vad: &'a VoiceActivityDetector,
    work: &'a SyncSender<CommandAudio>,
    latest_partial: &'a Mutex<Option<CommandAudio>>,
    events: &'a Sender<VoiceEvent>,
    control: &'a ControlState,
    preroll: VecDeque<[f32; VAD_FRAME]>,
    keyword_samples: usize,
    preview: Vec<f32>,
    next_preview: usize,
    listening: Option<(Instant, u64)>,
    was_playing: bool,
}

impl<'a> Capture<'a> {
    fn new(
        keyword: &'a KeywordSpotter,
        vad: &'a VoiceActivityDetector,
        work: &'a SyncSender<CommandAudio>,
        latest_partial: &'a Mutex<Option<CommandAudio>>,
        events: &'a Sender<VoiceEvent>,
        control: &'a ControlState,
    ) -> Self {
        vad.reset();
        Self {
            keyword,
            keyword_stream: keyword.create_stream(),
            vad,
            work,
            latest_partial,
            events,
            control,
            preroll: VecDeque::with_capacity(PREROLL),
            keyword_samples: 0,
            preview: Vec::new(),
            next_preview: SAMPLE_RATE as usize * 6 / 5,
            listening: None,
            was_playing: false,
        }
    }

    fn emit(&self, event: VoiceEvent) {
        if !self.control.stopped.load(Ordering::Acquire) {
            let _ = self.events.send(event);
        }
    }

    fn listen(&mut self, microphone: Microphone, host: &cpal::Host) -> Result<(), String> {
        let mut pending = Vec::with_capacity(VAD_FRAME * 2);
        let mut device_check = Instant::now();
        while !self.control.stopped.load(Ordering::Acquire) {
            if microphone.failed.load(Ordering::Acquire) {
                return Err("Microphone disconnected. Waiting for the default input.".into());
            }
            if device_check.elapsed() >= Duration::from_secs(2) {
                device_check = Instant::now();
                let next = host
                    .default_input_device()
                    .and_then(|device| device.id().ok());
                if microphone.id != next {
                    return Ok(());
                }
            }
            if microphone.lost.swap(false, Ordering::AcqRel) {
                while microphone.frames.try_recv().is_ok() {}
                microphone.resampler.reset();
                pending.clear();
                self.rearm();
            }
            match microphone.frames.recv_timeout(Duration::from_millis(40)) {
                Ok(frame) => {
                    pending.extend(microphone.resampler.resample(&frame, false));
                    let (chunks, remaining) = pending.as_chunks::<VAD_FRAME>();
                    for samples in chunks {
                        self.process(samples);
                    }
                    let used = pending.len() - remaining.len();
                    pending.drain(..used);
                }
                Err(RecvTimeoutError::Timeout) => self.timeout(),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Windows microphone input stopped unexpectedly.".into())
                }
            }
        }
        Ok(())
    }

    fn process(&mut self, samples: &[f32; VAD_FRAME]) {
        let playing = self.control.playing.load(Ordering::Acquire);
        if playing != self.was_playing {
            self.was_playing = playing;
            self.reset_keyword();
        }
        if self.listening.is_some() {
            // At barge-in, wait for the UI to stop the playback process before using the VAD.
            if !playing {
                self.vad.accept_waveform(samples);
                if !self.vad.is_empty() {
                    self.finish();
                } else {
                    self.offer_partial(samples);
                }
            }
            self.timeout();
            return;
        }
        if playing && self.control.playback_has_wake_word.load(Ordering::Acquire) {
            return;
        }
        if !playing {
            if self.preroll.len() == PREROLL {
                self.preroll.pop_front();
            }
            self.preroll.push_back(*samples);
        }
        self.keyword_stream.accept_waveform(SAMPLE_RATE, samples);
        self.keyword_samples += samples.len();
        while self.keyword.is_ready(&self.keyword_stream) {
            self.keyword.decode(&self.keyword_stream);
            if let Some(result) = self
                .keyword
                .get_result(&self.keyword_stream)
                .filter(|result| result.keyword == "Sana")
            {
                let generation = self.control.generation.fetch_add(1, Ordering::AcqRel) + 1;
                if playing {
                    self.emit(VoiceEvent::PlaybackCancelled);
                }
                self.emit(VoiceEvent::Wake);
                self.emit(VoiceEvent::Listening);
                self.listening = Some((Instant::now(), generation));
                self.vad.reset();
                let post_wake_frames = result.timestamps.last().map_or(PREROLL, |end| {
                    let command_start =
                        ((result.start_time + end + 0.14) * SAMPLE_RATE as f32) as usize;
                    self.keyword_samples.saturating_sub(command_start) / VAD_FRAME
                });
                let skip = self.preroll.len().saturating_sub(post_wake_frames);
                for preceding in self.preroll.drain(..).skip(skip) {
                    self.vad.accept_waveform(&preceding);
                }
                break;
            }
        }
    }

    fn timeout(&mut self) {
        if self
            .listening
            .is_some_and(|(since, _)| since.elapsed() >= MAX_COMMAND)
        {
            self.vad.flush();
            self.finish();
        }
    }

    fn offer_partial(&mut self, samples: &[f32]) {
        if !self.control.partials.load(Ordering::Acquire) {
            return;
        }
        self.preview.extend_from_slice(samples);
        let (_, generation) = self.listening.expect("partial requires a listening turn");
        if self.preview.len() >= self.next_preview && self.vad.detected() {
            if let Ok(mut slot) = self.latest_partial.lock() {
                *slot = Some(CommandAudio {
                    generation,
                    samples: self.preview.clone(),
                });
            }
            self.next_preview += SAMPLE_RATE as usize;
        }
    }

    fn finish(&mut self) {
        let Some((_, generation)) = self.listening.take() else {
            return;
        };
        self.control.finalizing.store(generation, Ordering::Release);
        let mut samples = vec![];
        while let Some(segment) = self.vad.front() {
            samples.extend_from_slice(segment.samples());
            self.vad.pop();
        }
        self.vad.reset();
        self.reset_keyword();
        self.reset_preview();
        if samples.is_empty() {
            self.emit(VoiceEvent::Armed);
            return;
        }
        self.emit(VoiceEvent::Transcribing);
        if let Err(TrySendError::Full(_)) = self.work.try_send(CommandAudio {
            generation,
            samples,
        }) {
            self.emit(VoiceEvent::Busy);
            self.emit(VoiceEvent::Armed);
        }
    }

    fn rearm(&mut self) {
        let was_listening = self.listening.take().is_some();
        self.vad.reset();
        self.reset_keyword();
        self.reset_preview();
        if was_listening {
            self.emit(VoiceEvent::Armed);
        }
    }

    fn reset_keyword(&mut self) {
        self.keyword_stream = self.keyword.create_stream();
        self.keyword_samples = 0;
        self.preroll.clear();
    }

    fn reset_preview(&mut self) {
        self.preview.clear();
        self.next_preview = SAMPLE_RATE as usize * 6 / 5;
        if let Ok(mut slot) = self.latest_partial.lock() {
            slot.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_a_leading_wake_word() {
        assert_eq!(command_text("Sana, open calculator."), "open calculator.");
        assert_eq!(command_text("Sana."), "");
        assert_eq!(command_text("Sanatorium"), "Sanatorium");
        assert_eq!(command_text("Open Sana."), "Open Sana.");
        assert_eq!(command_text("சானா, வணக்கம்"), "வணக்கம்");
    }

    #[test]
    fn stop_and_playback_state_are_independent() {
        let state = Arc::new(ControlState::default());
        let voice = VoiceControl(Arc::clone(&state));
        voice.set_playing(true);
        assert!(state.playing.load(Ordering::Acquire));
        drop(voice);
        assert!(state.stopped.load(Ordering::Acquire));
    }

    #[test]
    #[ignore = "needs locally installed speech assets and a synthetic 16 kHz WAV"]
    fn decodes_generated_audio_without_a_microphone() {
        let models = PathBuf::from(std::env::var_os("SANA_TEST_MODELS").expect("model path"));
        let fixture = std::env::var("SANA_TEST_WAV").expect("fixture path");
        assert!(models_ready(&models));
        let wave = sherpa_onnx::Wave::read(&fixture).expect("synthetic test WAV");
        let config = VoiceConfig {
            models,
            wake_threshold: 0.15,
            language: "auto",
        };
        let model_load = Instant::now();
        let keyword = create_keyword(&config).unwrap();
        let vad = create_vad(&config.models).unwrap();
        let recognizer = create_recognizer(&config).unwrap();
        let load_ms = model_load.elapsed().as_millis();
        let (audio, queued) = mpsc::sync_channel(1);
        let (events, received) = mpsc::channel();
        let control = ControlState::default();
        let partial = Mutex::new(None);
        let mut capture = Capture::new(&keyword, &vad, &audio, &partial, &events, &control);
        let detection = Instant::now();
        for samples in wave
            .samples()
            .chunks(VAD_FRAME)
            .chain(std::iter::repeat_n(&[0.0; VAD_FRAME][..], 32))
        {
            let mut frame = [0.0; VAD_FRAME];
            frame[..samples.len()].copy_from_slice(samples);
            capture.process(&frame);
        }
        let detection_ms = detection.elapsed().as_millis();
        vad.flush();
        capture.finish();
        let observed = received.try_iter().collect::<Vec<_>>();
        assert!(matches!(
            &observed[..],
            [
                VoiceEvent::Wake,
                VoiceEvent::Listening,
                VoiceEvent::Transcribing
            ]
        ));
        let speech = queued.try_recv().expect("detected command waveform");
        let started_asr = Instant::now();
        let transcript = recognize(&recognizer, &speech.samples, config.language);
        let asr_ms = started_asr.elapsed().as_millis();
        assert!(
            transcript.to_lowercase().contains("calculator"),
            "{transcript}"
        );
        println!("Local model load {load_ms} ms, fixture wake/VAD compute {detection_ms} ms, transcription {asr_ms} ms.");
    }

    #[test]
    #[ignore = "needs the optional verified model and a public Tamil 16 kHz WAV"]
    fn decodes_public_tamil_audio_with_the_optional_engine() {
        let models =
            PathBuf::from(std::env::var_os("SANA_TEST_OMNI_MODELS").expect("optional model path"));
        let audio = std::env::var("SANA_TEST_OMNI_WAV").expect("public Tamil WAV path");
        assert!(omnilingual_ready(&models));
        let wave = sherpa_onnx::Wave::read(&audio).expect("public Tamil WAV");
        let config = VoiceConfig {
            models,
            wake_threshold: 0.4,
            language: "omni",
        };
        let model = create_recognizer(&config).expect("Omnilingual recognizer");
        let transcript = recognize(&model, wave.samples(), config.language);
        assert!(transcript
            .chars()
            .any(|letter| ('\u{0B80}'..='\u{0BFF}').contains(&letter)));
    }
}
