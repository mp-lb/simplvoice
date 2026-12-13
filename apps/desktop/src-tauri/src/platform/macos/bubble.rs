//! The recording bubble: a small window floating above the others at the
//! bottom of the screen, with a level meter and a stop button while
//! recording, then the result. It's the window's own page drawn as the
//! bubble (src/Bubble.tsx), told what to show with events: "bubble" (a
//! `View`) and "bubble-level" (the peak level in dBFS, every 40 ms).
//! It's on unless the user turns it off.

use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

const LABEL: &str = "bubble";
/// Room for the pill and its shadow, in points.
const WIDTH: f64 = 248.0;
const HEIGHT: f64 = 72.0;
/// Space between the bubble and the bottom of the screen (or the Dock).
const MARGIN: f64 = 12.0;
/// Level frames come at 100 Hz; the meter draws one bar per 40 ms.
const FRAMES_PER_BAR: u32 = 4;

/// Bumped each time a recording starts, so a hide scheduled for an earlier
/// dictation doesn't hide this one.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Whether this dictation's result is showing, to hide after a cancel.
static OUTCOME_SHOWN: AtomicBool = AtomicBool::new(false);

/// What the bubble shows.
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum View {
    Recording,
    Transcribing,
    Outcome { outcome: String },
}

/// The bubble as the window shows it.
#[derive(Serialize)]
pub struct Info {
    pub supported: bool,
    pub on: bool,
    pub text: String,
}

pub fn info() -> Info {
    Info {
        supported: true,
        on: is_on(),
        text: "Shows a level meter while you record, then the result".into(),
    }
}

fn off_file() -> PathBuf {
    super::settings_dir().join("bubble-off")
}

fn is_on() -> bool {
    !off_file().exists()
}

pub fn enable() -> anyhow::Result<()> {
    if off_file().exists() {
        std::fs::remove_file(off_file())?;
    }
    Ok(())
}

pub fn disable() -> anyhow::Result<()> {
    std::fs::create_dir_all(super::settings_dir())?;
    std::fs::write(off_file(), "")?;
    hide();
    Ok(())
}

/// Follows the dictation: idle, recording or transcribing.
pub fn set_state(state: &str) {
    if !is_on() {
        return;
    }
    match state {
        "recording" => {
            GENERATION.fetch_add(1, Ordering::SeqCst);
            OUTCOME_SHOWN.store(false, Ordering::SeqCst);
            show(View::Recording);
        }
        "transcribing" => send(View::Transcribing),
        // A cancelled dictation has no result to show.
        _ if !OUTCOME_SHOWN.load(Ordering::SeqCst) => hide(),
        _ => {}
    }
}

/// Shows how the dictation ended for a moment, then hides.
pub fn set_outcome(outcome: &str) {
    if !is_on() {
        return;
    }
    OUTCOME_SHOWN.store(true, Ordering::SeqCst);
    send(View::Outcome {
        outcome: outcome.into(),
    });
    let hold = match outcome {
        "ok" => 1500,
        "no_speech" | "empty" => 1400,
        _ => 2400,
    };
    let generation = GENERATION.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(hold));
        if GENERATION.load(Ordering::SeqCst) == generation {
            hide();
        }
    });
}

/// A callback for the recorder that sends the meter one level per bar.
pub fn level_sender() -> crate::dictation::recorder::LevelFn {
    let mut frames = 0;
    let mut peak = f32::NEG_INFINITY;
    Box::new(move |db| {
        peak = peak.max(db);
        frames += 1;
        if frames == FRAMES_PER_BAR {
            if let Some(app) = super::app() {
                let _ = app.emit_to(LABEL, "bubble-level", peak);
            }
            frames = 0;
            peak = f32::NEG_INFINITY;
        }
    })
}

/// Closes the bubble, as simplvoice quits.
pub fn close() {
    if let Some(window) = super::app().and_then(|app| app.get_webview_window(LABEL)) {
        let _ = window.close();
    }
}

fn send(view: View) {
    if let Some(app) = super::app() {
        let _ = app.emit_to(LABEL, "bubble", view);
    }
}

fn hide() {
    let Some(app) = super::app() else { return };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.hide();
        }
    });
}

fn show(view: View) {
    let Some(app) = super::app() else { return };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(LABEL) {
            Some(window) => {
                send(view);
                window
            }
            // A new bubble reads its first view before it draws.
            None => match build(&handle, &view) {
                Ok(window) => window,
                Err(e) => return log::warn!("opening the recording bubble: {e}"),
            },
        };
        place(&handle, &window);
        let _ = window.show();
    });
}

fn build(app: &AppHandle, view: &View) -> tauri::Result<WebviewWindow> {
    let script = format!(
        "window.__SIMPLVOICE_BUBBLE__ = {};",
        serde_json::to_string(view).unwrap_or_default()
    );
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("simplvoice")
        .initialization_script(&script)
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        // Never takes focus from the app the user is dictating into, but
        // its stop button takes a click.
        .focusable(false)
        .focused(false)
        .accept_first_mouse(true)
        .visible(false)
        .build()
}

/// Puts the bubble at the bottom middle of the screen the pointer is on.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let x = area.position.x as f64 + (area.size.width as f64 - WIDTH * scale) / 2.0;
    let y = area.position.y as f64 + area.size.height as f64 - (HEIGHT + MARGIN) * scale;
    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}
