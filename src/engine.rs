//! The speech model, on a worker thread of its own so loading and
//! transcribing never block the UI. Requests run in order, so a dictation
//! sent while a model loads waits for it.

use crate::models::{self, Engine as Kind};
use std::sync::mpsc;
use transcribe_rs::onnx::{Quantization, parakeet::ParakeetModel};
use transcribe_rs::whisper_cpp::WhisperEngine;
use transcribe_rs::{SpeechModel, TranscribeOptions};

pub enum Request {
    Load(&'static str),
    Unload,
    Transcribe(Vec<f32>),
}

pub enum Event {
    Loaded(Result<&'static str, String>),
    Transcribed(Result<String, String>),
}

pub struct Engine {
    tx: mpsc::Sender<Request>,
}

impl Engine {
    pub fn spawn(events: async_channel::Sender<Event>) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || run(rx, events))
            .expect("start engine thread");
        Self { tx }
    }

    pub fn send(&self, request: Request) {
        let _ = self.tx.send(request);
    }
}

fn run(rx: mpsc::Receiver<Request>, events: async_channel::Sender<Event>) {
    let mut loaded: Option<(&'static str, Box<dyn SpeechModel>)> = None;
    for request in rx {
        match request {
            Request::Load(id) => {
                if loaded.as_ref().is_some_and(|(current, _)| *current == id) {
                    let _ = events.send_blocking(Event::Loaded(Ok(id)));
                    continue;
                }
                loaded = None; // Free the old model before loading the next.
                let result = load(id).map(|model| {
                    loaded = Some((id, model));
                    id
                });
                let _ = events.send_blocking(Event::Loaded(result));
            }
            Request::Unload => loaded = None,
            Request::Transcribe(samples) => {
                let result = match loaded.as_mut() {
                    None => Err("No model is loaded".to_string()),
                    Some((_, model)) => model
                        .transcribe(&samples, &TranscribeOptions::default())
                        .map(|r| r.text)
                        .map_err(|e| e.to_string()),
                };
                let _ = events.send_blocking(Event::Transcribed(result));
            }
        }
    }
}

fn load(id: &'static str) -> Result<Box<dyn SpeechModel>, String> {
    let model = models::find(id).ok_or_else(|| format!("Unknown model {id}"))?;
    let started = std::time::Instant::now();
    let path = model.load_path();
    let loaded: Box<dyn SpeechModel> = match model.engine {
        Kind::Parakeet => {
            Box::new(ParakeetModel::load(&path, &Quantization::Int8).map_err(|e| e.to_string())?)
        }
        Kind::Whisper => Box::new(WhisperEngine::load(&path).map_err(|e| e.to_string())?),
    };
    log::info!("loaded {id} in {:?}", started.elapsed());
    Ok(loaded)
}
