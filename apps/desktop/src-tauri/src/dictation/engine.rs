//! The speech model, on a worker thread of its own so loading and
//! transcribing never block the UI. Requests run in order, so a dictation
//! sent while a model loads waits for it.

use super::models::{self, Engine as Kind};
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
    pub fn spawn(events: impl Fn(Event) + Send + 'static) -> Self {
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

fn run(rx: mpsc::Receiver<Request>, events: impl Fn(Event)) {
    let mut loaded: Option<(&'static str, Model)> = None;
    for request in rx {
        match request {
            Request::Load(id) => {
                if loaded.as_ref().is_some_and(|(current, _)| *current == id) {
                    events(Event::Loaded(Ok(id)));
                    continue;
                }
                loaded = None; // Free the old model before loading the next.
                let result = load(id).map(|model| {
                    loaded = Some((id, model));
                    id
                });
                events(Event::Loaded(result));
            }
            Request::Unload => loaded = None,
            Request::Transcribe(samples) => {
                let result = match loaded.as_mut() {
                    None => Err("No model is loaded".to_string()),
                    Some((id, model)) => model
                        .transcribe(&samples, &options(id))
                        .map(|r| r.text)
                        .map_err(|e| e.to_string()),
                };
                events(Event::Transcribed(result));
            }
        }
    }
}

/// A loaded model. Whisper gets no prompt: a prompt of dictionary words
/// made it write only "-", or the end of the prompt, for some recordings.
type Model = Box<dyn SpeechModel>;

fn load(id: &'static str) -> Result<Model, String> {
    let model = models::find(id).ok_or_else(|| format!("Unknown model {id}"))?;
    let started = std::time::Instant::now();
    let path = model.load_path();
    let loaded: Model = match model.engine {
        Kind::Parakeet => {
            Box::new(ParakeetModel::load(&path, &Quantization::Int8).map_err(|e| e.to_string())?)
        }
        Kind::Whisper => Box::new(WhisperEngine::load(&path).map_err(|e| e.to_string())?),
    };
    log::info!("loaded {id} in {:?}", started.elapsed());
    Ok(loaded)
}

// Language detection runs an extra encoder pass, even for English-only models.
fn options(id: &str) -> TranscribeOptions {
    TranscribeOptions {
        language: id.ends_with(".en").then(|| "en".into()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_detection_only_for_english_models() {
        for model in models::CATALOG {
            let language = match model.id {
                "whisper-base.en" | "whisper-small.en" => Some("en"),
                _ => None,
            };
            assert_eq!(options(model.id).language.as_deref(), language);
        }
    }
}
