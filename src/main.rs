mod app;
mod control;
mod dictation;
mod platform;

use std::process::ExitCode;

pub const APP_ID: &str = "dev.mp-lb.Simplvoice";

const USAGE: &str = "\
simplvoice: local voice dictation

Usage:
  simplvoice                 open the window (starts simplvoice if needed)
  simplvoice --background    start without opening the window
  simplvoice toggle          start recording, or stop and transcribe
  simplvoice stop            stop recording and transcribe
  simplvoice cancel          stop without transcribing
  simplvoice quit            quit the running simplvoice
";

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
