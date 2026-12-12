//! The running app: a GApplication that stays alive in the background (so
//! the model stays loaded), owns the dictation state machine and history,
//! and shows the window on demand. A dictation goes: record, transcribe
//! (locally or in the cloud), clean up (optional), then the clipboard.

use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::process::ExitCode;
use std::rc::{Rc, Weak};

use crate::cloud;
use crate::config::Config;
use crate::dictionary;
use crate::engine::{self, Engine, Request};
use crate::history::{self, Entry};
use crate::recorder::Recorder;
use crate::runtime::Runtime;
use crate::{APP_ID, models, output, secrets, window};

pub fn run(background: bool) -> ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    let controller: Rc<OnceCell<Rc<Controller>>> = Rc::default();
    let skip_activate = Cell::new(background);

    app.connect_startup({
        let controller = controller.clone();
        move |app| {
            gtk::Window::set_default_icon_name(APP_ID);
            match Controller::new(app) {
                Ok(c) => {
                    add_actions(app, &c);
                    // Keep running with no window open.
                    std::mem::forget(app.hold());
                    let _ = controller.set(c);
                }
                Err(e) => {
                    eprintln!("simplvoice: {e}");
                    app.quit();
                }
            }
        }
    });
    app.connect_activate({
        let controller = controller.clone();
        move |_| {
            if skip_activate.replace(false) {
                return;
            }
            if let Some(c) = controller.get() {
                c.show_window();
            }
        }
    });
    app.connect_shutdown({
        let controller = controller.clone();
        move |_| {
            if let Some(c) = controller.get() {
                c.runtime.stop();
            }
        }
    });
    // Registering runs startup (in the first instance), so handlers come first.
    if let Err(e) = app.register(gio::Cancellable::NONE) {
        eprintln!("simplvoice: {e}");
        return ExitCode::FAILURE;
    }
    if app.is_remote() && background {
        return ExitCode::SUCCESS; // Already running.
    }
    let code = app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
    ExitCode::from(code.get() as u8)
}

fn add_actions(app: &adw::Application, controller: &Rc<Controller>) {
    type Handler = fn(&Controller);
    let actions: [(&str, Handler); 4] = [
        ("toggle", Controller::toggle),
        ("stop", Controller::stop),
        ("cancel", Controller::cancel),
        ("quit", |c| c.app.quit()),
    ];
    for (name, handler) in actions {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(controller);
        action.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                handler(&c);
            }
        });
        app.add_action(&action);
    }
}

enum State {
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
pub enum ModelStatus {
    Missing,
    Loading,
    Ready,
    Failed(String),
}

/// Results of the cloud steps of a dictation, from worker threads.
enum CloudEvent {
    Transcribed(Result<String, String>),
    CleanedUp {
        /// The text before cleanup, used if cleanup fails.
        raw: String,
        result: Result<String, String>,
    },
}

enum DownloadEvent {
    Progress(&'static str, f64),
    Done(&'static str, Result<(), String>),
}

pub struct Controller {
    app: adw::Application,
    engine: Engine,
    runtime: Runtime,
    config: RefCell<Config>,
    /// Past dictations, oldest first.
    history: RefCell<Vec<Entry>>,
    /// Bumped whenever `history` changes, so the window rebuilds its list
    /// only then.
    history_rev: Cell<u64>,
    /// Replacements applied to each dictation, sorted.
    dictionary: RefCell<Vec<dictionary::Entry>>,
    /// Bumped whenever `dictionary` changes, like `history_rev`.
    dictionary_rev: Cell<u64>,
    state: RefCell<State>,
    model_status: RefCell<ModelStatus>,
    downloads: RefCell<HashMap<&'static str, f64>>,
    download_tx: async_channel::Sender<DownloadEvent>,
    cloud_tx: async_channel::Sender<CloudEvent>,
    /// API keys from the keyring, by [`cloud::OPENROUTER`] or
    /// [`cloud::ENDPOINT`].
    keys: RefCell<HashMap<&'static str, String>>,
    /// Set when a dictation is cancelled while it's being transcribed.
    discard_result: Cell<bool>,
    /// The history entry being transcribed, if history is on.
    job: Cell<Option<Job>>,
    window: RefCell<glib::WeakRef<adw::ApplicationWindow>>,
    listener: RefCell<Option<Box<dyn Fn()>>>,
    errors: RefCell<Vec<String>>,
}

impl Controller {
    fn new(app: &adw::Application) -> anyhow::Result<Rc<Self>> {
        let (engine_tx, engine_rx) = async_channel::unbounded();
        let (download_tx, download_rx) = async_channel::unbounded();
        let (cloud_tx, cloud_rx) = async_channel::unbounded();
        let keys = [cloud::OPENROUTER, cloud::ENDPOINT]
            .into_iter()
            .filter_map(|name| Some((name, secrets::get(name)?)))
            .collect();
        let controller = Rc::new(Self {
            app: app.clone(),
            engine: Engine::spawn(engine_tx),
            runtime: Runtime::start()?,
            config: RefCell::new(Config::load()),
            history: RefCell::new(history::load()),
            history_rev: Cell::new(0),
            dictionary: RefCell::new(dictionary::load()),
            dictionary_rev: Cell::new(0),
            state: RefCell::new(State::Idle),
            model_status: RefCell::new(ModelStatus::Missing),
            downloads: RefCell::default(),
            download_tx,
            cloud_tx,
            keys: RefCell::new(keys),
            discard_result: Cell::new(false),
            job: Cell::new(None),
            window: RefCell::default(),
            listener: RefCell::default(),
            errors: RefCell::default(),
        });
        listen(&controller, engine_rx, Self::on_engine);
        listen(&controller, download_rx, Self::on_download);
        listen(&controller, cloud_rx, Self::on_cloud);
        controller.load_selected();
        crate::bubble::update();
        Ok(controller)
    }

    // Window and change notifications.

    pub fn show_window(self: &Rc<Self>) {
        if let Some(window) = self.window.borrow().upgrade() {
            window.present();
            return;
        }
        let window = window::build(&self.app, self);
        self.window.borrow().set(Some(&window));
        window.present();
    }

    /// The open window registers here to refresh itself when anything changes.
    pub fn set_listener(&self, listener: Option<Box<dyn Fn()>>) {
        self.listener.replace(listener);
    }

    fn notify(&self) {
        if let Some(listener) = self.listener.borrow().as_ref() {
            listener();
        }
    }

    fn report(&self, error: String) {
        log::error!("{error}");
        self.errors.borrow_mut().push(error);
        self.notify();
    }

    /// Errors not shown yet; the window shows them as toasts.
    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut self.errors.borrow_mut())
    }

    // What the window shows.

    pub fn selected_model(&self) -> String {
        self.config.borrow().model.clone()
    }

    pub fn download_progress(&self, id: &str) -> Option<f64> {
        self.downloads.borrow().get(id).copied()
    }

    pub fn has_model(&self) -> bool {
        *self.model_status.borrow() != ModelStatus::Missing
    }

    pub fn status_text(&self) -> String {
        match &*self.state.borrow() {
            State::Recording(_) => return "Recording".into(),
            State::Transcribing => return "Transcribing".into(),
            State::Idle => {}
        }
        match &*self.model_status.borrow() {
            ModelStatus::Missing => match self.selected_model().as_str() {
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

    fn load_selected(&self) {
        let id = self.selected_model();
        if id == cloud::OPENROUTER || id == cloud::ENDPOINT {
            // Nothing to load, so free the memory of a local model.
            self.engine.send(Request::Unload);
            *self.model_status.borrow_mut() = if self.transcriber().is_some() {
                ModelStatus::Ready
            } else {
                ModelStatus::Missing
            };
            self.notify();
            return;
        }
        match models::find(&id).filter(|m| m.is_downloaded()) {
            Some(model) => {
                *self.model_status.borrow_mut() = ModelStatus::Loading;
                self.engine.send(Request::Load(model.id));
            }
            None => {
                *self.model_status.borrow_mut() = ModelStatus::Missing;
                self.engine.send(Request::Unload);
            }
        }
        self.notify();
    }

    pub fn select_model(&self, id: &str) {
        if self.selected_model() == id {
            return;
        }
        self.config.borrow_mut().model = id.to_string();
        self.save_config();
        self.load_selected();
    }

    pub fn config(&self) -> Config {
        self.config.borrow().clone()
    }

    /// Changes settings other than the model and history, such as the cloud
    /// options.
    pub fn update_config(&self, change: impl FnOnce(&mut Config)) {
        change(&mut self.config.borrow_mut());
        self.save_config();
        self.load_selected();
    }

    // Cloud.

    pub fn has_key(&self, name: &str) -> bool {
        self.keys.borrow().contains_key(name)
    }

    pub fn key(&self, name: &str) -> String {
        self.keys.borrow().get(name).cloned().unwrap_or_default()
    }

    /// Stores an API key in the keyring, or removes it when empty.
    pub fn set_key(&self, name: &'static str, key: &str, label: &str) {
        match secrets::set(name, key, label) {
            Ok(()) if key.trim().is_empty() => {
                self.keys.borrow_mut().remove(name);
            }
            Ok(()) => {
                self.keys.borrow_mut().insert(name, key.trim().to_string());
            }
            Err(e) => self.report(format!("Couldn't save the key: {e}")),
        }
        self.load_selected();
    }

    /// The cloud transcription to use, if one is selected and set up.
    fn transcriber(&self) -> Option<cloud::Transcriber> {
        let config = self.config.borrow();
        let non_empty = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
        match config.model.as_str() {
            cloud::OPENROUTER => Some(cloud::Transcriber::OpenRouter {
                key: self.keys.borrow().get(cloud::OPENROUTER)?.clone(),
                model: non_empty(&config.openrouter.transcription_model)?,
            }),
            cloud::ENDPOINT => Some(cloud::Transcriber::Endpoint {
                url: non_empty(&config.endpoint.url)?,
                key: self.keys.borrow().get(cloud::ENDPOINT).cloned(),
                model: non_empty(&config.endpoint.model)?,
            }),
            _ => None,
        }
    }

    /// The cleanup to run, if it's on and set up.
    fn cleanup(&self) -> Option<cloud::Cleanup> {
        let config = self.config.borrow();
        let model = config.openrouter.cleanup_model.trim();
        if !config.cleanup.enabled || model.is_empty() {
            return None;
        }
        Some(cloud::Cleanup {
            key: self.keys.borrow().get(cloud::OPENROUTER)?.clone(),
            model: model.to_string(),
            instructions: config.cleanup.instructions.clone(),
            glossary: dictionary::glossary(&self.dictionary.borrow()),
        })
    }

    fn save_config(&self) {
        if let Err(e) = self.config.borrow().save() {
            self.report(format!("Couldn't save settings: {e}"));
        }
    }

    // History.

    pub fn history_enabled(&self) -> bool {
        self.config.borrow().history
    }

    pub fn set_history_enabled(&self, enabled: bool) {
        if self.history_enabled() == enabled {
            return;
        }
        self.config.borrow_mut().history = enabled;
        self.save_config();
        self.history_changed();
    }

    /// Past dictations, oldest first.
    pub fn history(&self) -> Vec<Entry> {
        self.history.borrow().clone()
    }

    pub fn history_rev(&self) -> u64 {
        self.history_rev.get()
    }

    /// The history entry being transcribed now, if any.
    pub fn transcribing(&self) -> Option<i64> {
        self.job.get().map(|job| job.at_ms)
    }

    pub fn delete_history_entry(&self, at_ms: i64) {
        if self.transcribing() == Some(at_ms) {
            self.cancel();
        }
        self.history.borrow_mut().retain(|e| e.at_ms != at_ms);
        if let Err(e) = history::delete_recording(at_ms) {
            self.report(format!("Couldn't delete the recording: {e}"));
        }
        self.save_history();
    }

    pub fn clear_history(&self) {
        if self.job.get().is_some() {
            self.cancel();
        }
        self.history.borrow_mut().clear();
        if let Err(e) = history::delete_recordings() {
            self.report(format!("Couldn't delete the recordings: {e}"));
        }
        self.save_history();
    }

    fn save_history(&self) {
        if let Err(e) = history::save(&self.history.borrow()) {
            self.report(format!("Couldn't save history: {e}"));
        }
        self.history_changed();
    }

    pub fn has_recording(&self, at_ms: i64) -> bool {
        history::recording(at_ms).is_some()
    }

    /// The space recordings take, in bytes.
    pub fn recordings_size(&self) -> u64 {
        history::recordings_size()
    }

    /// Deletes the recordings of dictations from before `before_ms` that
    /// were transcribed, keeping their text. Recordings without text stay,
    /// so they can still be transcribed.
    pub fn free_up_space(&self, before_ms: i64) {
        let ids: Vec<i64> = self
            .history
            .borrow()
            .iter()
            .filter(|e| e.text.is_some() && e.at_ms < before_ms)
            .filter(|e| self.transcribing() != Some(e.at_ms))
            .map(|e| e.at_ms)
            .collect();
        for at_ms in ids {
            if let Err(e) = history::delete_recording(at_ms) {
                self.report(format!("Couldn't delete a recording: {e}"));
                break;
            }
        }
        self.history_changed();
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
    fn record(&self, samples: &[f32]) -> Option<i64> {
        if !self.history_enabled() {
            return None;
        }
        let entry = Entry::new();
        let saved =
            history::save_recording(entry.at_ms, samples).and_then(|()| history::append(&entry));
        if let Err(e) = saved {
            self.report(format!("Couldn't save history: {e}"));
        }
        let at_ms = entry.at_ms;
        self.history.borrow_mut().push(entry);
        self.history_changed();
        Some(at_ms)
    }

    fn update_entry(&self, at_ms: i64, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self
            .history
            .borrow_mut()
            .iter_mut()
            .find(|e| e.at_ms == at_ms)
        {
            change(entry);
        }
        self.save_history();
    }

    fn history_changed(&self) {
        self.history_rev.set(self.history_rev.get() + 1);
        self.notify();
    }

    // Dictionary.

    pub fn dictionary(&self) -> Vec<dictionary::Entry> {
        self.dictionary.borrow().clone()
    }

    pub fn dictionary_rev(&self) -> u64 {
        self.dictionary_rev.get()
    }

    /// Adds an entry, or changes the one whose `from` was `replacing`.
    pub fn save_dictionary_entry(&self, replacing: Option<&str>, entry: dictionary::Entry) {
        let mut entries = self.dictionary();
        if let Some(from) = replacing {
            entries.retain(|e| e.from() != from);
        }
        self.set_dictionary(dictionary::merge(entries, [entry]));
    }

    pub fn delete_dictionary_entry(&self, from: &str) {
        let mut entries = self.dictionary();
        entries.retain(|e| e.from() != from);
        self.set_dictionary(entries);
    }

    /// Adds the entries in a JSON file, replacing any with the same `from`.
    /// Returns how many it read.
    pub fn import_dictionary(&self, path: &std::path::Path) -> anyhow::Result<usize> {
        let imported = dictionary::read(path)?;
        let count = imported.len();
        self.set_dictionary(dictionary::merge(self.dictionary(), imported));
        Ok(count)
    }

    pub fn export_dictionary(&self, path: &std::path::Path) -> anyhow::Result<()> {
        dictionary::write(path, &self.dictionary.borrow())
    }

    fn set_dictionary(&self, entries: Vec<dictionary::Entry>) {
        if let Err(e) = dictionary::save(&entries) {
            self.report(format!("Couldn't save the dictionary: {e}"));
        }
        *self.dictionary.borrow_mut() = entries;
        self.dictionary_rev.set(self.dictionary_rev.get() + 1);
        self.notify();
    }

    // Models.

    pub fn download(&self, id: &'static str) {
        let Some(model) = models::find(id) else {
            return;
        };
        if self.downloads.borrow_mut().insert(id, 0.0).is_some() {
            return; // Already downloading.
        }
        let tx = self.download_tx.clone();
        std::thread::spawn(move || {
            let result = model
                .download(|fraction| {
                    let _ = tx.send_blocking(DownloadEvent::Progress(id, fraction));
                })
                .map_err(|e| e.to_string());
            let _ = tx.send_blocking(DownloadEvent::Done(id, result));
        });
        self.notify();
    }

    pub fn delete(&self, id: &str) {
        let Some(model) = models::find(id) else {
            return;
        };
        if let Err(e) = model.delete() {
            self.report(format!("Couldn't delete {}: {e}", model.name));
        }
        if self.selected_model() == id {
            self.load_selected();
        } else {
            self.notify();
        }
    }

    fn on_download(&self, event: DownloadEvent) {
        match event {
            DownloadEvent::Progress(id, fraction) => {
                self.downloads.borrow_mut().insert(id, fraction);
            }
            DownloadEvent::Done(id, result) => {
                self.downloads.borrow_mut().remove(id);
                match result {
                    Ok(()) if self.selected_model() == id => self.load_selected(),
                    Ok(()) => {}
                    Err(e) => self.report(format!("Download failed: {e}")),
                }
            }
        }
        self.notify();
    }

    // Dictation.

    pub fn toggle(&self) {
        let recording = matches!(*self.state.borrow(), State::Recording(_));
        if recording {
            self.stop();
        } else {
            self.start();
        }
    }

    fn start(&self) {
        if !matches!(*self.state.borrow(), State::Idle) {
            return; // Still transcribing the last dictation.
        }
        if *self.model_status.borrow() == ModelStatus::Missing {
            self.app.activate(); // Nothing to transcribe with: open the window.
            return;
        }
        match Recorder::start(self.runtime.level_sender()) {
            Ok(recorder) => {
                *self.state.borrow_mut() = State::Recording(recorder);
                self.runtime.set_state("recording");
            }
            Err(e) => {
                self.runtime.set_outcome("error");
                self.report(format!("Couldn't start recording: {e}"));
            }
        }
        self.notify();
    }

    pub fn stop(&self) {
        let State::Recording(recorder) = self.state.replace(State::Transcribing) else {
            return;
        };
        let samples = recorder.finish();
        let job = self
            .record(&samples)
            .map(|at_ms| Job { at_ms, fresh: true });
        self.transcribe(samples, job);
    }

    /// Transcribes a recording in history again, and copies the text.
    pub fn retranscribe(&self, at_ms: i64) {
        if !matches!(*self.state.borrow(), State::Idle) {
            return self.report("Wait for the current dictation to finish".into());
        }
        if *self.model_status.borrow() != ModelStatus::Ready {
            return self.report(self.status_text());
        }
        match history::load_recording(at_ms) {
            Ok(samples) => {
                *self.state.borrow_mut() = State::Transcribing;
                self.transcribe(
                    samples,
                    Some(Job {
                        at_ms,
                        fresh: false,
                    }),
                );
            }
            Err(e) => self.report(format!("Couldn't transcribe it again: {e}")),
        }
    }

    fn transcribe(&self, samples: Vec<f32>, job: Option<Job>) {
        self.discard_result.set(false);
        self.job.set(job);
        if job.is_some() {
            self.history_changed();
        }
        let hints = dictionary::hints(&self.dictionary.borrow());
        match self.transcriber() {
            Some(transcriber) => {
                let tx = self.cloud_tx.clone();
                std::thread::spawn(move || {
                    let result = transcriber
                        .transcribe(&samples, hints.as_deref())
                        .map_err(|e| e.to_string());
                    let _ = tx.send_blocking(CloudEvent::Transcribed(result));
                });
            }
            None => self.engine.send(Request::Transcribe { samples, hints }),
        }
        self.runtime.set_state("transcribing");
        self.notify();
    }

    pub fn cancel(&self) {
        match self.state.replace(State::Idle) {
            State::Recording(recorder) => drop(recorder),
            State::Transcribing => {
                // Transcribing can't be interrupted; drop its result instead.
                self.discard_result.set(true);
                *self.state.borrow_mut() = State::Transcribing;
                // A cancelled dictation isn't kept; a recording transcribed
                // again stays as it was.
                if let Some(Job { at_ms, fresh: true }) = self.job.take() {
                    self.delete_history_entry(at_ms);
                }
                self.history_changed();
                return;
            }
            State::Idle => return,
        }
        self.runtime.set_state("idle");
        self.notify();
    }

    fn on_engine(&self, event: engine::Event) {
        match event {
            engine::Event::Loaded(result) => {
                // Ignore a load that a newer selection has replaced.
                let current = self.selected_model();
                *self.model_status.borrow_mut() = match result {
                    Ok(id) if id == current => ModelStatus::Ready,
                    Ok(_) => return,
                    Err(e) => ModelStatus::Failed(e),
                };
            }
            engine::Event::Transcribed(result) => self.transcribed(result),
        }
        self.notify();
    }

    fn on_cloud(&self, event: CloudEvent) {
        match event {
            CloudEvent::Transcribed(result) => self.transcribed(result),
            CloudEvent::CleanedUp { raw, result } => {
                if !self.discard_result.get() {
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
        }
        self.notify();
    }

    /// Hands the transcript to cleanup if it's on, or delivers it.
    fn transcribed(&self, result: Result<String, String>) {
        if self.discard_result.get() {
            return self.finish();
        }
        if let Ok(text) = &result {
            let raw = output::clean(text);
            if let (false, Some(cleanup)) = (raw.is_empty(), self.cleanup()) {
                let tx = self.cloud_tx.clone();
                std::thread::spawn(move || {
                    let result = cleanup.run(&raw).map_err(|e| e.to_string());
                    let _ = tx.send_blocking(CloudEvent::CleanedUp { raw, result });
                });
                return; // Still transcribing until cleanup is done.
            }
        }
        self.deliver(result);
        self.finish();
    }

    fn finish(&self) {
        self.discard_result.set(false);
        if self.job.take().is_some() {
            self.history_changed();
        }
        *self.state.borrow_mut() = State::Idle;
        self.runtime.set_state("idle");
    }

    fn deliver(&self, result: Result<String, String>) {
        let outcome = match result
            .map(|text| dictionary::apply(&output::clean(&text), &self.dictionary.borrow()))
        {
            Ok(text) if text.is_empty() => {
                match self.job.get() {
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
                if let Some(job) = self.job.get() {
                    self.update_entry(job.at_ms, |entry| {
                        entry.text = Some(text.clone());
                        entry.error = None;
                    });
                }
                match output::copy(&text) {
                    Ok(()) => "ok",
                    Err(e) => {
                        self.report(format!("Couldn't copy the text: {e}"));
                        "output_failed"
                    }
                }
            }
            Err(e) => {
                if let Some(job) = self.job.get() {
                    self.update_entry(job.at_ms, |entry| entry.error = Some(e.clone()));
                }
                self.report(format!("Couldn't transcribe: {e}"));
                "error"
            }
        };
        self.runtime.set_outcome(outcome);
    }
}

/// Handles events from a worker thread on the main loop, for as long as the
/// controller lives.
fn listen<T: 'static>(
    controller: &Rc<Controller>,
    rx: async_channel::Receiver<T>,
    handler: fn(&Controller, T),
) {
    let weak: Weak<Controller> = Rc::downgrade(controller);
    glib::spawn_future_local(async move {
        while let Ok(event) = rx.recv().await {
            match weak.upgrade() {
                Some(c) => handler(&c, event),
                None => break,
            }
        }
    });
}
