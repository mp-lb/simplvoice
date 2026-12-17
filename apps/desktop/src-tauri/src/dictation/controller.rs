//! The dictation state machine, history, dictionary and models, owned by one
//! thread of its own. Everything else talks to it by sending it closures, so
//! nothing needs a lock, and the microphone stream stays on the thread that
//! opened it. A dictation goes: record, transcribe (locally or in the
//! cloud), clean up (optional), then the clipboard.
//!
//! After each change it tells its observer what changed, as [`Event`]s that
//! carry the whole of that part, ready to show.

use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

use super::cloud;
use super::config::Config;
use super::dictionary;
use super::engine::{self, Engine, Request};
use super::history::{self, Entry};
use super::models;
use super::recorder::Recorder;
use super::text;
use crate::platform::{self, Runtime};

/// What changed, for whoever shows it.
pub enum Event {
    Status(Box<Status>),
    History(History),
    Dictionary(Vec<dictionary::Entry>),
    /// Something went wrong that the user should hear about.
    Error(String),
    /// Nothing can be dictated yet, so the window should open.
    ShowWindow,
}

/// Everything the window shows, in one go.
#[derive(Serialize)]
pub struct Snapshot {
    pub status: Status,
    pub history: History,
    pub dictionary: Vec<dictionary::Entry>,
}

#[derive(Clone, Serialize)]
pub struct Status {
    /// idle, recording or transcribing.
    pub state: &'static str,
    /// A sentence on whether dictation works, and if not, why.
    pub text: String,
    /// Whether the selected model can be used (or is loading).
    pub has_model: bool,
    pub models: Vec<ModelInfo>,
    pub config: Config,
    /// Which API keys are in the keyring, by [`cloud::OPENROUTER`] or
    /// [`cloud::ENDPOINT`].
    pub keys: HashMap<&'static str, bool>,
}

#[derive(Clone, Serialize)]
pub struct ModelInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub size: u64,
    pub downloaded: bool,
    /// The fraction downloaded, while it downloads.
    pub progress: Option<f64>,
}

#[derive(Clone, Serialize)]
pub struct History {
    pub enabled: bool,
    /// Newest first.
    pub entries: Vec<HistoryEntry>,
    /// The entry being transcribed now, if any.
    pub transcribing: Option<i64>,
    /// The space recordings take, in bytes.
    pub recordings_size: u64,
}

#[derive(Clone, Serialize)]
pub struct HistoryEntry {
    #[serde(flatten)]
    pub entry: Entry,
    pub has_recording: bool,
}

/// Work for the controller's thread.
type Work = Box<dyn FnOnce(&mut State) + Send>;

/// A handle to the controller; clones share it.
#[derive(Clone)]
pub struct Controller {
    tx: mpsc::Sender<Work>,
}

impl Controller {
    pub fn spawn(observer: impl Fn(Event) + Send + 'static) -> anyhow::Result<Self> {
        let (tx, rx) = mpsc::channel::<Work>();
        let (ready_tx, ready_rx) = mpsc::channel();
        let inbox = tx.clone();
        std::thread::Builder::new()
            .name("controller".into())
            .spawn(move || {
                let mut state = match State::new(inbox) {
                    Ok(state) => {
                        let _ = ready_tx.send(Ok(()));
                        state
                    }
                    Err(e) => return drop(ready_tx.send(Err(e))),
                };
                for job in rx {
                    job(&mut state);
                    state.flush(&observer);
                }
            })?;
        ready_rx.recv()??;
        Ok(Self { tx })
    }

    /// Runs `job` on the controller's thread, without waiting for it.
    pub fn run(&self, job: impl FnOnce(&mut State) + Send + 'static) {
        let _ = self.tx.send(Box::new(job));
    }

    /// Runs `job` on the controller's thread and returns what it returns.
    pub fn ask<R: Send + 'static>(&self, job: impl FnOnce(&mut State) -> R + Send + 'static) -> R {
        let (tx, rx) = mpsc::sync_channel(1);
        self.run(move |state| {
            let _ = tx.send(job(state));
        });
        rx.recv().expect("the controller thread stopped")
    }
}

enum Dictation {
    Idle,
    Recording(Recorder),
    Transcribing,
}

/// The history entry a transcription is for.
#[derive(Clone, Copy)]
struct Job {
    at_ms: i64,
    /// A new dictation, rather than a recording transcribed again.
    fresh: bool,
}

#[derive(Clone, PartialEq)]
enum ModelStatus {
    Missing,
    Loading,
    Ready,
    Failed(String),
}

/// What changed since the observer last heard.
#[derive(Default)]
struct Changed {
    status: bool,
    history: bool,
    dictionary: bool,
    show_window: bool,
}

pub struct State {
    /// Where work for this thread goes.
    inbox: mpsc::Sender<Work>,
    engine: Engine,
    runtime: Runtime,
    config: Config,
    /// Past dictations, oldest first.
    history: Vec<Entry>,
    /// Replacements applied to each dictation, sorted.
    dictionary: Vec<dictionary::Entry>,
    dictation: Dictation,
    model_status: ModelStatus,
    downloads: HashMap<&'static str, f64>,
    /// API keys from the keyring, by [`cloud::OPENROUTER`] or
    /// [`cloud::ENDPOINT`].
    keys: HashMap<&'static str, String>,
    /// Set when a dictation is cancelled while it's being transcribed.
    discard_result: bool,
    /// The history entry being transcribed, if history is on.
    job: Option<Job>,
    changed: Changed,
    errors: Vec<String>,
}

impl State {
    fn new(inbox: mpsc::Sender<Work>) -> anyhow::Result<Self> {
        let engine_inbox = inbox.clone();
        let engine = Engine::spawn(move |event| {
            let _ = engine_inbox.send(Box::new(move |s: &mut State| s.on_engine(event)));
        });
        let keys = [cloud::OPENROUTER, cloud::ENDPOINT]
            .into_iter()
            .filter_map(|name| Some((name, platform::secrets::get(name)?)))
            .collect();
        let mut state = Self {
            inbox,
            engine,
            runtime: Runtime::start()?,
            config: Config::load(),
            history: history::load(),
            dictionary: dictionary::load(),
            dictation: Dictation::Idle,
            model_status: ModelStatus::Missing,
            downloads: HashMap::new(),
            keys,
            discard_result: false,
            job: None,
            changed: Changed::default(),
            errors: Vec::new(),
        };
        state.load_selected();
        Ok(state)
    }

    /// Runs `task` on a thread of its own, then `done` with its result back
    /// on the controller's thread.
    fn background<T: Send + 'static>(
        &self,
        task: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut State, T) + Send + 'static,
    ) {
        let inbox = self.inbox.clone();
        std::thread::spawn(move || {
            let result = task();
            let _ = inbox.send(Box::new(move |s: &mut State| done(s, result)));
        });
    }

    /// Tells the observer what changed.
    fn flush(&mut self, observer: &impl Fn(Event)) {
        let changed = std::mem::take(&mut self.changed);
        if changed.status {
            observer(Event::Status(Box::new(self.status())));
        }
        if changed.history {
            observer(Event::History(self.history_view()));
        }
        if changed.dictionary {
            observer(Event::Dictionary(self.dictionary.clone()));
        }
        for error in self.errors.drain(..) {
            observer(Event::Error(error));
        }
        if changed.show_window {
            observer(Event::ShowWindow);
        }
    }

    fn notify(&mut self) {
        self.changed.status = true;
    }

    fn report(&mut self, error: String) {
        log::error!("{error}");
        self.errors.push(error);
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            status: self.status(),
            history: self.history_view(),
            dictionary: self.dictionary.clone(),
        }
    }

    /// Removes the files other programs read, as simplvoice quits.
    pub fn shut_down(&mut self) {
        self.runtime.stop();
    }

    fn status(&self) -> Status {
        Status {
            state: match self.dictation {
                Dictation::Idle => "idle",
                Dictation::Recording(_) => "recording",
                Dictation::Transcribing => "transcribing",
            },
            text: self.status_text(),
            has_model: self.model_status != ModelStatus::Missing,
            models: models::CATALOG
                .iter()
                .map(|m| ModelInfo {
                    id: m.id,
                    name: m.name,
                    summary: m.summary,
                    size: m.size(),
                    downloaded: m.is_downloaded(),
                    progress: self.downloads.get(m.id).copied(),
                })
                .collect(),
            config: self.config.clone(),
            keys: [cloud::OPENROUTER, cloud::ENDPOINT]
                .into_iter()
                .map(|name| (name, self.keys.contains_key(name)))
                .collect(),
        }
    }

    fn status_text(&self) -> String {
        match self.dictation {
            Dictation::Recording(_) => return "Recording".into(),
            Dictation::Transcribing => return "Transcribing".into(),
            Dictation::Idle => {}
        }
        match &self.model_status {
            ModelStatus::Missing => match self.config.model.as_str() {
                cloud::OPENROUTER => "Add an OpenRouter API key to start dictating".into(),
                cloud::ENDPOINT => "Set up the speech-to-text API to start dictating".into(),
                _ => "Download a model to start dictating".into(),
            },
            ModelStatus::Loading => "Loading the model".into(),
            ModelStatus::Ready => "Ready".into(),
            ModelStatus::Failed(e) => format!("Couldn't load the model: {e}"),
        }
    }

    // Models.

    fn load_selected(&mut self) {
        let id = self.config.model.clone();
        if id == cloud::OPENROUTER || id == cloud::ENDPOINT {
            // Nothing to load, so free the memory of a local model.
            self.engine.send(Request::Unload);
            self.model_status = if self.transcriber().is_some() {
                ModelStatus::Ready
            } else {
                ModelStatus::Missing
            };
        } else {
            match models::find(&id).filter(|m| m.is_downloaded()) {
                Some(model) => {
                    self.model_status = ModelStatus::Loading;
                    self.engine.send(Request::Load(model.id));
                }
                None => {
                    self.model_status = ModelStatus::Missing;
                    self.engine.send(Request::Unload);
                }
            }
        }
        self.notify();
    }

    /// Replaces the settings, and loads the model they pick if it changed.
    pub fn set_config(&mut self, config: Config) {
        let history_changed = config.history != self.config.history;
        self.config = config;
        self.save_config();
        if history_changed {
            self.changed.history = true;
        }
        self.load_selected();
    }

    /// Stores an API key in the keyring, or removes it when empty.
    pub fn set_key(&mut self, name: &str, key: &str) {
        let Some(name) = [cloud::OPENROUTER, cloud::ENDPOINT]
            .into_iter()
            .find(|n| *n == name)
        else {
            return;
        };
        let label = match name {
            cloud::OPENROUTER => "OpenRouter API key",
            _ => "Speech-to-text API key",
        };
        match platform::secrets::set(name, key, label) {
            Ok(()) if key.trim().is_empty() => {
                self.keys.remove(name);
            }
            Ok(()) => {
                self.keys.insert(name, key.trim().to_string());
            }
            Err(e) => self.report(format!("Couldn't save the key: {e}")),
        }
        self.load_selected();
    }

    /// The cloud transcription to use, if one is selected and set up.
    fn transcriber(&self) -> Option<cloud::Transcriber> {
        let config = &self.config;
        let non_empty = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
        match config.model.as_str() {
            cloud::OPENROUTER => Some(cloud::Transcriber::OpenRouter {
                key: self.keys.get(cloud::OPENROUTER)?.clone(),
                model: non_empty(&config.openrouter.transcription_model)?,
            }),
            cloud::ENDPOINT => Some(cloud::Transcriber::Endpoint {
                url: non_empty(&config.endpoint.url)?,
                key: self.keys.get(cloud::ENDPOINT).cloned(),
                model: non_empty(&config.endpoint.model)?,
            }),
            _ => None,
        }
    }

    /// The cleanup to run, if it's on and set up.
    fn cleanup(&self) -> Option<cloud::Cleanup> {
        let config = &self.config;
        let model = config.openrouter.cleanup_model.trim();
        if !config.cleanup.enabled || model.is_empty() {
            return None;
        }
        Some(cloud::Cleanup {
            key: self.keys.get(cloud::OPENROUTER)?.clone(),
            model: model.to_string(),
            level: config.cleanup.level,
            instructions: config.cleanup.instructions.clone(),
            glossary: dictionary::glossary(&self.dictionary),
        })
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.report(format!("Couldn't save settings: {e}"));
        }
    }

    pub fn download(&mut self, id: &str) {
        let Some(model) = models::find(id) else {
            return;
        };
        if self.downloads.insert(model.id, 0.0).is_some() {
            return; // Already downloading.
        }
        let inbox = self.inbox.clone();
        self.background(
            move || {
                model
                    .download(|fraction| {
                        let _ = inbox.send(Box::new(move |s: &mut State| {
                            if let Some(progress) = s.downloads.get_mut(model.id) {
                                *progress = fraction;
                                s.notify();
                            }
                        }));
                    })
                    .map_err(|e| e.to_string())
            },
            move |s, result| {
                s.downloads.remove(model.id);
                match result {
                    Ok(()) if s.config.model == model.id => s.load_selected(),
                    Ok(()) => {}
                    Err(e) => s.report(format!("Download failed: {e}")),
                }
                s.notify();
            },
        );
        self.notify();
    }

    pub fn delete_model(&mut self, id: &str) {
        let Some(model) = models::find(id) else {
            return;
        };
        if let Err(e) = model.delete() {
            self.report(format!("Couldn't delete {}: {e}", model.name));
        }
        if self.config.model == id {
            self.load_selected();
        }
        self.notify();
    }

    fn on_engine(&mut self, event: engine::Event) {
        match event {
            engine::Event::Loaded(result) => {
                // Ignore a load that a newer selection has replaced.
                self.model_status = match result {
                    Ok(id) if id == self.config.model => ModelStatus::Ready,
                    Ok(_) => return,
                    Err(e) => ModelStatus::Failed(e),
                };
            }
            engine::Event::Transcribed(result) => self.transcribed(result),
        }
        self.notify();
    }

    // History.

    fn history_view(&self) -> History {
        let recorded = history::recorded();
        History {
            enabled: self.config.history,
            entries: self
                .history
                .iter()
                .rev()
                .map(|entry| HistoryEntry {
                    has_recording: recorded.ids.contains(&entry.at_ms),
                    entry: entry.clone(),
                })
                .collect(),
            transcribing: self.job.map(|job| job.at_ms),
            recordings_size: recorded.size,
        }
    }

    fn transcribing(&self) -> Option<i64> {
        self.job.map(|job| job.at_ms)
    }

    pub fn delete_history_entry(&mut self, at_ms: i64) {
        if self.transcribing() == Some(at_ms) {
            self.cancel();
        }
        self.history.retain(|e| e.at_ms != at_ms);
        if let Err(e) = history::delete_recording(at_ms) {
            self.report(format!("Couldn't delete the recording: {e}"));
        }
        self.save_history();
    }

    pub fn clear_history(&mut self) {
        if self.job.is_some() {
            self.cancel();
        }
        self.history.clear();
        if let Err(e) = history::delete_recordings() {
            self.report(format!("Couldn't delete the recordings: {e}"));
        }
        self.save_history();
    }

    fn save_history(&mut self) {
        if let Err(e) = history::save(&self.history) {
            self.report(format!("Couldn't save history: {e}"));
        }
        self.changed.history = true;
    }

    /// Deletes the recordings of dictations from before `before_ms` that
    /// were transcribed, keeping their text. Recordings without text stay,
    /// so they can still be transcribed.
    pub fn free_up_space(&mut self, before_ms: i64) {
        let transcribing = self.transcribing();
        let ids: HashSet<i64> = self
            .history
            .iter()
            .filter(|e| e.text.is_some() && e.at_ms < before_ms)
            .filter(|e| transcribing != Some(e.at_ms))
            .map(|e| e.at_ms)
            .collect();
        for at_ms in ids {
            if let Err(e) = history::delete_recording(at_ms) {
                self.report(format!("Couldn't delete a recording: {e}"));
                break;
            }
        }
        self.changed.history = true;
    }

    /// Copies an entry's recording to a WAV file.
    pub fn export_recording(&self, at_ms: i64, to: &std::path::Path) -> anyhow::Result<()> {
        let from = history::recording(at_ms)
            .ok_or_else(|| anyhow::anyhow!("its recording wasn't kept"))?;
        std::fs::copy(from, to)?;
        Ok(())
    }

    /// Keeps a new dictation's recording and adds it to history, not yet
    /// transcribed. Returns its id, or nothing if history is off.
    fn record(&mut self, samples: &[f32]) -> Option<i64> {
        if !self.config.history {
            return None;
        }
        let entry = Entry::new();
        let saved =
            history::save_recording(entry.at_ms, samples).and_then(|()| history::append(&entry));
        if let Err(e) = saved {
            self.report(format!("Couldn't save history: {e}"));
        }
        let at_ms = entry.at_ms;
        self.history.push(entry);
        self.changed.history = true;
        Some(at_ms)
    }

    fn update_entry(&mut self, at_ms: i64, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self.history.iter_mut().find(|e| e.at_ms == at_ms) {
            change(entry);
        }
        self.save_history();
    }

    // Dictionary.

    /// Adds an entry, or changes the one whose `from` was `replacing`.
    pub fn save_dictionary_entry(&mut self, replacing: Option<&str>, entry: dictionary::Entry) {
        let mut entries = self.dictionary.clone();
        if let Some(from) = replacing {
            entries.retain(|e| e.from() != from);
        }
        self.set_dictionary(dictionary::merge(entries, [entry]));
    }

    pub fn delete_dictionary_entry(&mut self, from: &str) {
        let mut entries = self.dictionary.clone();
        entries.retain(|e| e.from() != from);
        self.set_dictionary(entries);
    }

    /// Adds the entries in a JSON file, replacing any with the same `from`.
    /// Returns how many it read.
    pub fn import_dictionary(&mut self, path: &std::path::Path) -> anyhow::Result<usize> {
        let imported = dictionary::read(path)?;
        let count = imported.len();
        self.set_dictionary(dictionary::merge(self.dictionary.clone(), imported));
        Ok(count)
    }

    pub fn export_dictionary(&self, path: &std::path::Path) -> anyhow::Result<()> {
        dictionary::write(path, &self.dictionary)
    }

    fn set_dictionary(&mut self, entries: Vec<dictionary::Entry>) {
        if let Err(e) = dictionary::save(&entries) {
            self.report(format!("Couldn't save the dictionary: {e}"));
        }
        self.dictionary = entries;
        self.changed.dictionary = true;
    }

    // Dictation.

    pub fn toggle(&mut self) {
        if matches!(self.dictation, Dictation::Recording(_)) {
            self.stop();
        } else {
            self.start();
        }
    }

    fn start(&mut self) {
        if !matches!(self.dictation, Dictation::Idle) {
            return; // Still transcribing the last dictation.
        }
        if self.model_status == ModelStatus::Missing {
            self.changed.show_window = true; // Nothing to transcribe with.
            return;
        }
        match Recorder::start(self.runtime.level_sender()) {
            Ok(recorder) => {
                self.dictation = Dictation::Recording(recorder);
                self.runtime.set_state("recording");
            }
            Err(e) => {
                self.runtime.set_outcome("error");
                self.report(format!("Couldn't start recording: {e}"));
            }
        }
        self.notify();
    }

    pub fn stop(&mut self) {
        let Dictation::Recording(recorder) =
            std::mem::replace(&mut self.dictation, Dictation::Transcribing)
        else {
            return;
        };
        let samples = recorder.finish();
        let job = self
            .record(&samples)
            .map(|at_ms| Job { at_ms, fresh: true });
        self.transcribe(samples, job);
    }

    /// Transcribes a recording in history again, and copies the text.
    pub fn retranscribe(&mut self, at_ms: i64) {
        if !matches!(self.dictation, Dictation::Idle) {
            return self.report("Wait for the current dictation to finish".into());
        }
        if self.model_status != ModelStatus::Ready {
            return self.report(self.status_text());
        }
        match history::load_recording(at_ms) {
            Ok(samples) => {
                self.dictation = Dictation::Transcribing;
                let job = Job {
                    at_ms,
                    fresh: false,
                };
                self.transcribe(samples, Some(job));
            }
            Err(e) => self.report(format!("Couldn't transcribe it again: {e}")),
        }
    }

    fn transcribe(&mut self, samples: Vec<f32>, job: Option<Job>) {
        self.discard_result = false;
        self.job = job;
        if job.is_some() {
            self.changed.history = true;
        }
        match self.transcriber() {
            Some(transcriber) => {
                let hints = dictionary::hints(&self.dictionary);
                self.background(
                    move || {
                        transcriber
                            .transcribe(&samples, hints.as_deref())
                            .map_err(|e| e.to_string())
                    },
                    State::transcribed,
                )
            }
            None => self.engine.send(Request::Transcribe(samples)),
        }
        self.runtime.set_state("transcribing");
        self.notify();
    }

    pub fn cancel(&mut self) {
        match std::mem::replace(&mut self.dictation, Dictation::Idle) {
            Dictation::Recording(recorder) => {
                if self.config.history {
                    let samples = recorder.finish();
                    if !samples.is_empty() {
                        self.record(&samples);
                    }
                }
            }
            Dictation::Transcribing => {
                // Transcribing can't be interrupted; drop its result instead.
                self.discard_result = true;
                self.dictation = Dictation::Transcribing;
                // Keep the saved recording and any previous transcript.
                self.job = None;
                self.changed.history = true;
                return;
            }
            Dictation::Idle => return,
        }
        self.runtime.set_state("idle");
        self.notify();
    }

    /// Hands the transcript to cleanup if it's on, or delivers it.
    fn transcribed(&mut self, result: Result<String, String>) {
        if self.discard_result {
            return self.finish();
        }
        if let Ok(text) = &result {
            let raw = text::clean(text);
            if let (false, Some(cleanup)) = (raw.is_empty(), self.cleanup()) {
                self.background(
                    {
                        let raw = raw.clone();
                        move || cleanup.run(&raw).map_err(|e| e.to_string())
                    },
                    move |s, result| s.cleaned_up(raw, result),
                );
                return; // Still transcribing until cleanup is done.
            }
        }
        self.deliver(result);
        self.finish();
    }

    /// `raw` is the text before cleanup, used if cleanup fails.
    fn cleaned_up(&mut self, raw: String, result: Result<String, String>) {
        if !self.discard_result {
            match result {
                Ok(text) => self.deliver(Ok(text)),
                Err(e) => {
                    self.report(format!(
                        "Couldn't clean up the text, so it's copied as transcribed: {e}"
                    ));
                    self.deliver(Ok(raw));
                }
            }
        }
        self.finish();
    }

    fn finish(&mut self) {
        self.discard_result = false;
        if self.job.take().is_some() {
            self.changed.history = true;
        }
        self.dictation = Dictation::Idle;
        self.runtime.set_state("idle");
        self.notify();
    }

    fn deliver(&mut self, result: Result<String, String>) {
        let result = result.map(|text| dictionary::apply(&text::clean(&text), &self.dictionary));
        let outcome = match result {
            Ok(text) if text.is_empty() => {
                match self.job {
                    // Nothing said: don't keep it.
                    Some(Job { at_ms, fresh: true }) => self.delete_history_entry(at_ms),
                    Some(Job { at_ms, .. }) => self.update_entry(at_ms, |entry| {
                        entry.error = Some("No speech heard".into());
                    }),
                    None => {}
                }
                "no_speech"
            }
            Ok(text) => {
                if let Some(job) = self.job {
                    self.update_entry(job.at_ms, |entry| {
                        entry.text = Some(text.clone());
                        entry.error = None;
                    });
                }
                match platform::clipboard::copy(&text) {
                    Ok(()) => "ok",
                    Err(e) => {
                        self.report(format!("Couldn't copy the text: {e}"));
                        "output_failed"
                    }
                }
            }
            Err(e) => {
                if let Some(job) = self.job {
                    self.update_entry(job.at_ms, |entry| entry.error = Some(e.clone()));
                }
                self.report(format!("Couldn't transcribe: {e}"));
                "error"
            }
        };
        self.runtime.set_outcome(outcome);
    }
}
