// Hides the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(supported)]
mod app;
#[cfg(supported)]
mod control;
#[cfg(supported)]
mod dictation;
#[cfg(supported)]
mod platform;
#[cfg(not(supported))]
mod unsupported;

use std::process::ExitCode;

#[cfg(supported)]
pub const APP_ID: &str = "dev.mp-lb.Simplvoice";

#[cfg(supported)]
const USAGE: &str = "\
simplvoice: local voice dictation

Usage:
  simplvoice                 open the window (starts simplvoice if needed)
  simplvoice --background    start without opening the window
  simplvoice toggle          start recording, or stop and transcribe
  simplvoice stop            stop recording and transcribe
  simplvoice cancel          cancel without copying, keeping the audio if history is on
  simplvoice quit            quit the running simplvoice
";

#[cfg(not(supported))]
fn main() -> ExitCode {
    unsupported::run()
}

#[cfg(supported)]
fn main() -> ExitCode {
    platform::prepare();
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,simplvoice=info"),
    )
    .init();
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        None => start(false),
        Some("--background") => start(true),
        Some(action @ ("toggle" | "stop" | "cancel")) => control::remote(action),
        Some("quit") => control::quit(),
        Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprint!("Unknown argument: {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Starts simplvoice, or if it's already running, opens its window (unless
/// `background`).
#[cfg(supported)]
fn start(background: bool) -> ExitCode {
    match control::send(if background { "ping" } else { "show" }) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => app::run(background),
        Err(e) => {
            eprintln!("simplvoice: {e}");
            ExitCode::FAILURE
        }
    }
}
