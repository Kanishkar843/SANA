use crate::{
    bridge::{Bridge, Task},
    local::Local,
    speech::{chunks, Speech},
    voice::{self, VoiceConfig, VoiceControl, VoiceEvent},
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    process::Child,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    #[default]
    Booting,
    AuthRequired,
    Idle,
    WakeListening,
    Activated,
    Listening,
    Transcribing,
    Routing,
    ExecutingLocal,
    AwaitingConsent,
    ThinkingOnline,
    Speaking,
    Interrupted,
    Offline,
    Paused,
    Error,
    ShuttingDown,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub wake_enabled: bool,
    pub background: bool,
    pub captions: bool,
    pub sensitivity: f32,
    pub online: bool,
    pub news_at_launch: bool,
    pub retention_days: u32,
    pub autostart: bool,
    pub setup_complete: bool,
    pub speech_language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            wake_enabled: false,
            background: false,
            captions: false,
            sensitivity: 0.4,
            online: false,
            news_at_launch: false,
            retention_days: 30,
            autostart: false,
            setup_complete: false,
            speech_language: "auto".into(),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Consent {
    pub id: u64,
    pub text: String,
    #[serde(skip)]
    expires: Instant,
}

#[derive(Clone, Serialize)]
pub struct NewsItem {
    pub headline: String,
    pub source: String,
    pub date: String,
    #[serde(skip)]
    pub citation: String,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub revision: u64,
    pub phase: Phase,
    pub microphone: bool,
    pub paused: bool,
    pub settings: Settings,
    pub models: String,
    pub connected: bool,
    pub roots: Vec<String>,
    pub caption: String,
    pub notice: String,
    pub consent: Option<Consent>,
    pub news_status: String,
    pub news: Vec<NewsItem>,
}

#[derive(Default)]
struct Timings {
    started: Option<Instant>,
    marks: BTreeMap<&'static str, Instant>,
    measurements: BTreeMap<&'static str, VecDeque<u64>>,
}

impl Timings {
    fn begin(&mut self) {
        self.started = Some(Instant::now());
        self.marks.clear();
    }

    fn mark(&mut self, name: &'static str) {
        let Some(start) = self.started else { return };
        if self.marks.contains_key(name) {
            return;
        }
        let now = Instant::now();
        self.marks.insert(name, now);
        let samples = self.measurements.entry(name).or_default();
        if samples.len() >= 64 {
            samples.pop_front();
        }
        samples.push_back(now.duration_since(start).as_millis() as u64);
    }

    fn report(&self) -> String {
        if self.measurements.is_empty() {
            return "Run voice turns to collect timing samples.".into();
        }
        self.measurements
            .iter()
            .map(|(event, samples)| {
                let mut times: Vec<_> = samples.iter().copied().collect();
                times.sort_unstable();
                let count = times.len();
                let percentile = |p: usize| times[(count * p).div_ceil(100) - 1];
                format!(
                    "{event}: p50 {} ms, p95 {} ms, max {} ms (n={count})",
                    percentile(50),
                    percentile(95),
                    times[count - 1]
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct Runtime {
    pub state: Snapshot,
    pub local: Local,
    pub assets: PathBuf,
    pub resource: PathBuf,
    pub install: Option<Child>,
    pub wake_focus: bool,
    db: Connection,
    voice: Option<VoiceControl>,
    voice_events: Option<Receiver<VoiceEvent>>,
    speech: Option<Speech>,
    bridge: Option<Bridge>,
    current_question: Option<String>,
    reply: String,
    unsaid: String,
    timers: Timings,
    launch: Instant,
    caption_expires: Option<Instant>,
    mounted: bool,
    foreground: bool,
    remind_check: Instant,
    speaking_reminders: Vec<i64>,
    next_consent: u64,
    after_speech: Option<Phase>,
    launch_news_pending: bool,
}

impl Runtime {
    pub fn new(data_dir: PathBuf, assets: PathBuf, resource: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&data_dir)
            .map_err(|_| "The SANA data folder could not be created.")?;
        let local = Local::open(&data_dir)?;
        let db = Connection::open(data_dir.join("preferences.sqlite3"))
            .map_err(|_| "SANA preferences could not be opened.")?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS preferences (id INTEGER PRIMARY KEY CHECK (id = 1), settings TEXT NOT NULL)")
            .map_err(|_| "SANA preferences could not be initialized.")?;
        let previous = db
            .query_row("SELECT settings FROM preferences WHERE id = 1", [], |row| {
                row.get::<_, String>(0)
            })
            .ok();
        let settings = previous
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or_default();
        let roots = local.roots()?;
        let mut runtime = Self {
            state: Snapshot {
                revision: 0,
                phase: Phase::Booting,
                settings,
                microphone: false,
                paused: false,
                connected: false,
                models: String::new(),
                roots,
                caption: String::new(),
                notice: String::new(),
                consent: None,
                news_status: String::new(),
                news: vec![],
            },
            local,
            assets,
            resource,
            install: None,
            wake_focus: false,
            db,
            voice: None,
            voice_events: None,
            speech: None,
            bridge: None,
            current_question: None,
            reply: String::new(),
            unsaid: String::new(),
            timers: Timings::default(),
            launch: Instant::now(),
            caption_expires: None,
            mounted: false,
            foreground: true,
            remind_check: Instant::now(),
            speaking_reminders: vec![],
            next_consent: 0,
            after_speech: None,
            launch_news_pending: false,
        };
        runtime.update_assets_label();
        Ok(runtime)
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string(&self.state.settings)
            .map_err(|_| "Preferences could not be encoded.")?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO preferences (id, settings) VALUES (1, ?)",
                [json],
            )
            .map_err(|_| "Preferences could not be saved.")?;
        Ok(())
    }

    pub fn update_assets_label(&mut self) {
        self.state.models = if voice::models_ready(&self.assets) {
            if voice::omnilingual_ready(&self.assets) {
                "Local speech assets and the optional Tamil accuracy model are installed.".into()
            } else {
                "Local speech assets are installed.".into()
            }
        } else {
            "Speech assets are required for the microphone. The installer shows download sizes and licenses.".into()
        };
    }

    pub fn mounted(&mut self) {
        if self.mounted {
            return;
        }
        self.mounted = true;
        self.state.notice = format!(
            "Windows interface ready in {} ms.",
            self.launch.elapsed().as_millis()
        );
        self.say(
            &["Hello. SANA is ready.", "Innaiku enna solve panna porom??"],
            None,
        );
        self.sync_capture();
        self.launch_news_pending = self.state.settings.online && self.state.settings.news_at_launch;
        let _ = self.start_bridge(Task::Status, None);
    }

    pub fn set_foreground(&mut self, visible: bool) {
        self.foreground = visible;
        self.sync_capture();
    }

    fn base_phase(&self) -> Phase {
        if self.state.paused {
            Phase::Paused
        } else if self.state.microphone {
            Phase::WakeListening
        } else {
            Phase::Idle
        }
    }

    pub fn sync_capture(&mut self) {
        let wanted = self.mounted
            && self.state.settings.wake_enabled
            && !self.state.paused
            && (self.foreground || self.state.settings.background);
        if !wanted {
            self.stop_capture();
            if matches!(
                self.state.phase,
                Phase::WakeListening
                    | Phase::Activated
                    | Phase::Listening
                    | Phase::Transcribing
                    | Phase::Paused
            ) {
                self.state.phase = self.base_phase();
            }
            return;
        }
        if self.voice.is_some() || self.speech.is_some() {
            return;
        }
        if !voice::models_ready(&self.assets) {
            self.state.notice =
                "Install the local speech assets before enabling the wake word.".into();
            return;
        }
        let config = VoiceConfig {
            models: self.assets.clone(),
            wake_threshold: self.state.settings.sensitivity,
            language: match self.state.settings.speech_language.as_str() {
                "en" => "en",
                "ta" => "ta",
                "omni" => "omni",
                _ => "auto",
            },
        };
        let (send, receive) = mpsc::channel();
        match voice::start(config, send) {
            Ok(voice) => {
                voice.set_partials(self.state.settings.captions);
                self.voice = Some(voice);
                self.voice_events = Some(receive);
                self.state.notice = "Loading local speech assets…".into();
            }
            Err(error) => {
                self.state.notice = error;
                self.state.phase = Phase::Error;
            }
        }
    }

    pub fn stop_capture(&mut self) {
        if let Some(voice) = self.voice.take() {
            voice.stop();
        }
        self.voice_events.take();
        self.state.microphone = false;
    }

    pub fn update_caption_preference(&mut self) {
        if let Some(voice) = &self.voice {
            voice.set_partials(self.state.settings.captions);
        }
        if !self.state.settings.captions {
            self.state.caption.clear();
        }
    }

    pub fn toggle_pause(&mut self) {
        self.state.paused = !self.state.paused;
        self.state.notice = String::new();
        if self.state.paused {
            self.cancel_turn();
            self.stop_capture();
            self.state.phase = Phase::Paused;
        } else {
            self.state.phase = self.base_phase();
            self.sync_capture();
        }
    }

    pub fn cancel_turn(&mut self) {
        if self
            .bridge
            .as_ref()
            .is_some_and(|job| job.task == Task::Respond)
        {
            self.bridge.take();
        }
        self.speech.take();
        self.set_playing(false);
        self.state.consent = None;
        self.current_question = None;
        self.reply.clear();
        self.unsaid.clear();
        self.after_speech = None;
        self.speaking_reminders.clear();
    }

    fn set_playing(&self, playing: bool) {
        if let Some(voice) = &self.voice {
            voice.set_playing(playing);
            if !playing {
                voice.set_playback_has_wake_word(false);
            }
        }
    }

    fn ensure_speech(&mut self) -> bool {
        if self.speech.is_some() {
            return true;
        }
        match Speech::start() {
            Ok(speech) => {
                self.set_playing(true);
                self.speech = Some(speech);
                self.state.phase = Phase::Speaking;
                true
            }
            Err(_) => {
                self.state.notice = "The installed Windows voice could not start.".into();
                self.state.phase = Phase::Error;
                false
            }
        }
    }

    fn caption(&mut self, text: String) {
        if self.state.settings.captions {
            self.state.caption = text;
            self.caption_expires = Some(Instant::now() + Duration::from_secs(15));
        }
    }

    pub fn say(&mut self, lines: &[&str], after: Option<Phase>) {
        self.speech.take();
        self.set_playing(false);
        self.speaking_reminders.clear();
        if let Some(voice) = &self.voice {
            voice.set_playback_has_wake_word(
                lines
                    .iter()
                    .any(|line| line.to_lowercase().contains("sana")),
            );
        }
        self.after_speech = after;
        self.caption(lines.join(" "));
        if !self.ensure_speech() {
            return;
        }
        if let Some(speech) = &mut self.speech {
            for line in lines {
                speech.say(line);
            }
            speech.finish();
        }
    }

    pub fn start_bridge(&mut self, task: Task, input: Option<Value>) -> Result<(), String> {
        if self.bridge.is_some() {
            return Err("Another online operation is running.".into());
        }
        self.bridge = Some(Bridge::start(&self.resource, task, input)?);
        Ok(())
    }

    pub fn start_news(&mut self) -> Result<(), String> {
        if !self.state.settings.online || !self.state.connected {
            return Err("Connect ChatGPT and enable online questions to refresh the news.".into());
        }
        self.start_bridge(Task::News, None)?;
        self.state.news_status = "Refreshing headlines…".into();
        Ok(())
    }

    fn route(&mut self, transcript: String) {
        let transcript: String = transcript.trim().chars().take(1000).collect();
        if transcript.is_empty() {
            self.state.phase = self.base_phase();
            return;
        }
        self.timers.mark("stt_final");
        self.state.phase = Phase::Routing;
        self.caption(transcript.clone());
        let command = transcript
            .trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace())
            .to_lowercase();
        if matches!(
            command.as_str(),
            "pause listening" | "stop listening" | "mute sana"
        ) {
            if !self.state.paused {
                self.toggle_pause();
            }
            self.say(&["Listening paused."], Some(Phase::Paused));
            return;
        }
        if let Some(consent) = &self.state.consent {
            let id = consent.id;
            if matches!(command.as_str(), "yes" | "send it" | "send the question") {
                let _ = self.answer(id, true);
                return;
            }
            if matches!(command.as_str(), "no" | "cancel" | "do not send") {
                let _ = self.answer(id, false);
                return;
            }
        }
        self.state.phase = Phase::ExecutingLocal;
        match self.local.route(&transcript) {
            Ok(Some(reply)) => {
                self.timers.mark("route_complete");
                self.say(&[&reply], None);
            }
            Err(error) => self.say(&[&error], None),
            Ok(None) if self.state.settings.online && self.state.connected => {
                self.next_consent = self.next_consent.wrapping_add(1);
                self.state.consent = Some(Consent {
                    id: self.next_consent,
                    text: transcript,
                    expires: Instant::now() + Duration::from_secs(60),
                });
                self.say(
                    &["Send this question to ChatGPT? Say yes or cancel."],
                    Some(Phase::AwaitingConsent),
                );
            }
            Ok(None) => {
                self.timers.mark("route_complete");
                let message = if self.state.settings.online {
                    "Online reasoning is unavailable."
                } else {
                    "Online reasoning is unavailable. Try asking for the time, a calculation, or a local note."
                };
                self.say(&[message], Some(Phase::Offline));
            }
        }
    }

    pub fn answer(&mut self, id: u64, allowed: bool) -> Result<(), String> {
        if !self
            .state
            .consent
            .as_ref()
            .is_some_and(|item| item.id == id && item.expires > Instant::now())
        {
            return Err("The question expired. Ask it again.".into());
        }
        let consent = self.state.consent.take().expect("validated consent");
        self.speech.take();
        self.set_playing(false);
        if !allowed {
            self.state.phase = self.base_phase();
            return Ok(());
        }
        if !self.state.settings.online || !self.state.connected {
            self.state.phase = Phase::Offline;
            return Err("Online reasoning is unavailable.".into());
        }
        let history = self
            .local
            .history_for_online()?
            .into_iter()
            .flat_map(|(user, assistant)| {
                [
                    json!({ "role": "user", "content": user }),
                    json!({ "role": "assistant", "content": assistant }),
                ]
            })
            .collect::<Vec<_>>();
        self.start_bridge(
            Task::Respond,
            Some(json!({ "message": consent.text, "history": history })),
        )?;
        self.timers.mark("online_request_start");
        self.state.phase = Phase::ThinkingOnline;
        self.current_question = Some(consent.text);
        self.reply.clear();
        self.unsaid.clear();
        Ok(())
    }

    fn respond_error(&mut self, task: Task, error: &str) {
        self.state.notice = error.chars().take(300).collect();
        if task == Task::Respond {
            self.cancel_turn();
            self.say(&["Online reasoning is unavailable."], Some(Phase::Offline));
        }
        if task == Task::Connect {
            self.state.phase = Phase::AuthRequired;
        }
        if task == Task::News {
            self.state.news_status = "Current news could not be refreshed.".into();
        }
        self.launch_news_pending = false;
    }

    fn bridge_event(&mut self, task: Task, event: Value) -> bool {
        let event_type = event["type"].as_str().unwrap_or_default();
        match (task, event_type) {
            (_, "error") => {
                let message = event["message"]
                    .as_str()
                    .unwrap_or("The online operation failed.");
                if matches!(
                    event["code"].as_str(),
                    Some("auth_required" | "plan_disabled" | "invalid_grant")
                ) {
                    self.state.connected = false;
                }
                self.respond_error(task, message);
                true
            }
            (Task::Status | Task::Connect, "status") => {
                self.state.connected = event["connected"].as_bool() == Some(true)
                    && event["planEnabled"].as_bool() == Some(true);
                if task == Task::Connect {
                    self.state.notice = if self.state.connected {
                        "ChatGPT plan connected.".into()
                    } else {
                        "ChatGPT plan authorization was unavailable.".into()
                    };
                    self.state.phase = self.base_phase();
                }
                true
            }
            (Task::Connect, "browser") => {
                self.state.notice = "Review SANA’s permissions in your browser.".into();
                false
            }
            (Task::Respond, "delta") => {
                if let Some(delta) = event["text"].as_str() {
                    self.timers.mark("online_first_token");
                    let remaining = 6000_usize.saturating_sub(self.reply.chars().count());
                    let bounded: String = delta.chars().take(remaining).collect();
                    self.reply.push_str(&bounded);
                    self.caption(self.reply.clone());
                    for chunk in chunks(&mut self.unsaid, &bounded) {
                        self.timers.mark("tts_text_ready");
                        if chunk.to_lowercase().contains("sana") {
                            if let Some(voice) = &self.voice {
                                voice.set_playback_has_wake_word(true);
                            }
                        }
                        if self.ensure_speech() {
                            if let Some(speech) = &self.speech {
                                speech.say(&chunk);
                            }
                        }
                    }
                }
                false
            }
            (Task::Respond, "completed") => {
                let tail = std::mem::take(&mut self.unsaid);
                if !tail.trim().is_empty() && self.ensure_speech() {
                    if let Some(speech) = &self.speech {
                        speech.say(&tail);
                    }
                }
                if let Some(speech) = &mut self.speech {
                    speech.finish();
                }
                if let Some(question) = self.current_question.take() {
                    if let Err(error) = self.local.save_exchange(&question, &self.reply) {
                        self.state.notice = error;
                    }
                }
                if self.speech.is_none() {
                    self.state.phase = self.base_phase();
                }
                true
            }
            (Task::News, "news") => {
                self.update_news(&event);
                true
            }
            _ => false,
        }
    }

    fn update_news(&mut self, event: &Value) {
        let status = event["status"].as_str().unwrap_or_default();
        let items = event["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.state.news = items
            .iter()
            .take(8)
            .filter_map(|item| {
                Some(NewsItem {
                    headline: item["headline"].as_str()?.chars().take(200).collect(),
                    source: item["source"].as_str()?.chars().take(80).collect(),
                    date: item["publicationDate"].as_str()?.chars().take(40).collect(),
                    citation: item["citation"].as_str()?.chars().take(2048).collect(),
                })
            })
            .collect();
        self.state.news_status = match status {
            "fresh" => "News sources refreshed.".into(),
            "partial" => "Some news sources could not be refreshed.".into(),
            "cached" => format!(
                "Cached news · {} minutes old. Current news could not be refreshed.",
                event["cacheAgeSeconds"].as_u64().unwrap_or(0) / 60
            ),
            _ => "Current news could not be refreshed.".into(),
        };
        if self.launch_news_pending {
            self.launch_news_pending = false;
            if let Some(first) = self.state.news.first() {
                let label = if status == "cached" {
                    "From cached news"
                } else {
                    "In AI news"
                };
                let text = format!("{label}, {} reports: {}", first.source, first.headline);
                self.say(&[&text], None);
            } else {
                self.say(&["Current news could not be refreshed."], None);
            }
        }
    }

    pub fn diagnostics(&self) -> String {
        self.timers.report()
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if self
            .caption_expires
            .is_some_and(|until| Instant::now() >= until)
        {
            self.caption_expires = None;
            self.state.caption.clear();
            changed = true;
        }
        if self
            .state
            .consent
            .as_ref()
            .is_some_and(|value| value.expires <= Instant::now())
        {
            self.state.consent = None;
            self.state.phase = self.base_phase();
            changed = true;
        }
        for _ in 0..32 {
            let Some(event) = self
                .voice_events
                .as_ref()
                .and_then(|events| events.try_recv().ok())
            else {
                break;
            };
            changed = true;
            match event {
                VoiceEvent::Loading => self.state.notice = "Loading local speech assets…".into(),
                VoiceEvent::Armed => {
                    self.state.microphone = true;
                    if matches!(
                        self.state.phase,
                        Phase::Idle | Phase::Paused | Phase::Offline | Phase::Error
                    ) {
                        self.state.phase = Phase::WakeListening;
                    }
                    self.state.notice.clear();
                }
                VoiceEvent::Wake => {
                    if self.state.consent.is_none() {
                        self.cancel_turn();
                    }
                    self.wake_focus = true;
                    self.timers.begin();
                    self.timers.mark("wake_detected");
                    self.state.phase = Phase::Activated;
                }
                VoiceEvent::Listening => {
                    self.timers.mark("speech_start");
                    self.state.phase = Phase::Listening;
                }
                VoiceEvent::Transcribing => {
                    self.timers.mark("vad_end");
                    self.state.phase = Phase::Transcribing;
                }
                VoiceEvent::Partial(text) => {
                    self.timers.mark("first_stt_partial");
                    self.caption(text);
                }
                VoiceEvent::Transcript(transcript) => self.route(transcript),
                VoiceEvent::PlaybackCancelled => {
                    let consent = self.state.consent.take();
                    self.cancel_turn();
                    self.state.consent = consent;
                    self.state.phase = Phase::Interrupted;
                }
                VoiceEvent::Recovering(error) => {
                    self.state.microphone = false;
                    self.state.phase = Phase::Error;
                    self.state.notice = error;
                }
                VoiceEvent::Busy => {
                    self.state.notice = "Speech recognition is busy. Say Sana again.".into();
                    self.state.phase = self.base_phase();
                }
                VoiceEvent::Error(error) => {
                    self.stop_capture();
                    self.state.paused = true;
                    self.state.phase = Phase::Error;
                    self.state.notice = error;
                }
            }
        }
        if let Some(current) = &self.bridge {
            let task = current.task;
            for _ in 0..32 {
                let Some(result) = self.bridge.as_ref().map(Bridge::next) else {
                    break;
                };
                match result {
                    Ok(Some(event)) => {
                        changed = true;
                        if self.bridge_event(task, event) {
                            self.bridge.take();
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        self.bridge.take();
                        self.respond_error(task, &error);
                        changed = true;
                        break;
                    }
                }
            }
        }
        if let Some(result) = self.speech.as_mut().map(Speech::poll) {
            match result {
                Ok(None) => {}
                Ok(Some(status)) => {
                    self.speech.take();
                    self.set_playing(false);
                    let reminders = std::mem::take(&mut self.speaking_reminders);
                    if status.success() {
                        for id in reminders {
                            let _ = self.local.acknowledge_reminder(id);
                        }
                    }
                    self.timers.mark("speech_playback_end");
                    self.state.phase = if status.success() {
                        self.after_speech
                            .take()
                            .unwrap_or_else(|| self.base_phase())
                    } else {
                        Phase::Error
                    };
                    self.sync_capture();
                    changed = true;
                }
                Err(_) => {
                    self.speech.take();
                    self.set_playing(false);
                    self.state.phase = Phase::Error;
                    changed = true;
                }
            }
        }
        if self.launch_news_pending && self.bridge.is_none() && self.speech.is_none() {
            if self.start_news().is_err() {
                self.launch_news_pending = false;
            }
            changed = true;
        }
        if self.remind_check.elapsed() >= Duration::from_secs(15)
            && self.speech.is_none()
            && self.bridge.is_none()
            && self.state.consent.is_none()
            && matches!(
                self.state.phase,
                Phase::Idle | Phase::WakeListening | Phase::Paused | Phase::Offline
            )
        {
            self.remind_check = Instant::now();
            if let Ok(reminders) = self.local.due_reminders() {
                let reminders = &reminders[..reminders.len().min(3)];
                let message = reminders
                    .iter()
                    .map(|item| item.text.as_str())
                    .collect::<Vec<_>>()
                    .join(". ");
                if !message.is_empty() {
                    self.say(&[&format!("Reminder: {message}")], None);
                    if self.speech.is_some() {
                        self.speaking_reminders = reminders.iter().map(|item| item.id).collect();
                    }
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn shutdown(&mut self) {
        self.state.phase = Phase::ShuttingDown;
        self.stop_capture();
        self.speech.take();
        self.bridge.take();
        if let Some(mut install) = self.install.take() {
            let _ = install.kill();
            let _ = install.wait();
        }
    }
}
