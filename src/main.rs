mod app;
mod autostart;
mod bubble;
mod cloud;
mod config;
mod dictionary;
mod engine;
mod history;
mod models;
mod output;
mod recorder;
mod remote;
mod runtime;
mod secrets;
mod shortcut;
mod wav;
mod window;

use std::process::ExitCode;

pub const APP_ID: &str = "dev.mp_lb.Simplvoice";

const USAGE: &str = "\
simplvoice: local voice dictation

Usage:
  simplvoice                 open the window (starts simplvoice if needed)
  simplvoice --background    start without opening the window
  simplvoice toggle          start recording, or stop and transcribe
  simplvoice stop            stop recording and transcribe
  simplvoice cancel          stop without transcribing
";

fn main() -> ExitCode {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,simplvoice=info"),
    )
    .init();
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        None => app::run(false),
        Some("--background") => app::run(true),
        Some(action @ ("toggle" | "stop" | "cancel")) => remote::send(action),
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
