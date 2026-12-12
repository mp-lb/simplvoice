//! The running app: a GApplication that stays alive in the background (so
//! the model stays loaded), owns the dictation state machine and history,
//! and shows the window on demand.

use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::process::ExitCode;
use std::rc::{Rc, Weak};

use crate::config::Config;
use crate::dictionary;
use crate::engine::{self, Engine, Request};
use crate::history::{self, Entry};
use crate::recorder::Recorder;
use crate::runtime::Runtime;
use crate::{APP_ID, models, output, window};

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

#[derive(Clone, PartialEq)]
pub enum ModelStatus {
    Missing,
    Loading,
    Ready,
    Failed(String),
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
    /// Set when a dictation is cancelled while it's being transcribed.
    discard_result: Cell<bool>,
    window: RefCell<glib::WeakRef<adw::ApplicationWindow>>,
    listener: RefCell<Option<Box<dyn Fn()>>>,
    errors: RefCell<Vec<String>>,
}

impl Controller {
    fn new(app: &adw::Application) -> anyhow::Result<Rc<Self>> {
        let (engine_tx, engine_rx) = async_channel::unbounded();
        let (download_tx, download_rx) = async_channel::unbounded();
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
            discard_result: Cell::new(false),
            window: RefCell::default(),
            listener: RefCell::default(),
            errors: RefCell::default(),
        });
        listen(&controller, engine_rx, Self::on_engine);
        listen(&controller, download_rx, Self::on_download);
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
            ModelStatus::Missing => "Download a model to start dictating".into(),
            ModelStatus::Loading => "Loading the model".into(),
            ModelStatus::Ready => "Ready".into(),
            ModelStatus::Failed(e) => format!("Couldn't load the model: {e}"),
        }
    }

    // Models.

    fn load_selected(&self) {
        let id = self.selected_model();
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

    pub fn delete_history_entry(&self, at_ms: i64) {
        self.history.borrow_mut().retain(|e| e.at_ms != at_ms);
        self.save_history();
    }

    pub fn clear_history(&self) {
        self.history.borrow_mut().clear();
        self.save_history();
    }

    fn save_history(&self) {
        if let Err(e) = history::save(&self.history.borrow()) {
            self.report(format!("Couldn't save history: {e}"));
        }
        self.history_changed();
    }

    fn remember(&self, text: &str) {
        if !self.history_enabled() {
            return;
        }
        let entry = Entry::new(text.to_string());
        if let Err(e) = history::append(&entry) {
            self.report(format!("Couldn't save history: {e}"));
        }
        self.history.borrow_mut().push(entry);
        self.history_changed();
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
                self.discard_result.set(false);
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
        self.engine.send(Request::Transcribe {
            samples: recorder.finish(),
            hints: dictionary::hints(&self.dictionary.borrow()),
        });
        self.runtime.set_state("transcribing");
        self.notify();
    }

    pub fn cancel(&self) {
        match self.state.replace(State::Idle) {
            State::Recording(recorder) => drop(recorder),
            State::Transcribing => {
                // The engine can't be interrupted; drop its result instead.
                self.discard_result.set(true);
                *self.state.borrow_mut() = State::Transcribing;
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
            engine::Event::Transcribed(result) => {
                if !self.discard_result.replace(false) {
                    self.deliver(result);
                }
                *self.state.borrow_mut() = State::Idle;
                self.runtime.set_state("idle");
            }
        }
        self.notify();
    }

    fn deliver(&self, result: Result<String, String>) {
        let outcome = match result
            .map(|text| dictionary::apply(&output::clean(&text), &self.dictionary.borrow()))
        {
            Ok(text) if text.is_empty() => "no_speech",
            Ok(text) => {
                self.remember(&text);
                match output::copy(&text) {
                    Ok(()) => "ok",
                    Err(e) => {
                        self.report(format!("Couldn't copy the text: {e}"));
                        "output_failed"
                    }
                }
            }
            Err(e) => {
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
