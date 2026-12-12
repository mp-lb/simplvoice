//! Dictation itself: recording, models, transcription, history and the
//! dictionary. Nothing here knows about the window or the desktop; that's
//! `app` and `platform`.

pub mod cloud;
pub mod config;
pub mod controller;
pub mod dictionary;
pub mod engine;
pub mod history;
pub mod models;
pub mod paths;
pub mod recorder;
pub mod text;
pub mod wav;

pub use controller::{Controller, Event, State};
