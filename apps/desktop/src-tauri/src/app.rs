//! The running app: Tauri, kept alive with no window open so the model
//! stays loaded. It passes the controller's changes to the window as events
//! ("status", "history", "dictionary", "error"), and the window's requests
//! to the controller and the platform as commands.

use std::path::PathBuf;
use std::process::ExitCode;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::dictation::config::Config;
use crate::dictation::controller::Snapshot;
use crate::dictation::{Controller, Event, State, dictionary};
use crate::platform::{autostart, bubble, clipboard, shortcut};
use crate::{control, platform};

type Controlled<'a> = tauri::State<'a, Controller>;
type Result<T = ()> = std::result::Result<T, String>;

pub fn run(background: bool) -> ExitCode {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            #[cfg(target_os = "linux")]
            platform::rpm::download_rpm,
            #[cfg(target_os = "linux")]
            platform::rpm::install_rpm,
            snapshot,
            set_config,
            set_key,
            download_model,
            delete_model,
            retranscribe,
            delete_history_entry,
            clear_history,
            free_up_space,
            export_recording,
            save_dictionary_entry,
            delete_dictionary_entry,
            import_dictionary,
            export_dictionary,
            copy_text,
            quit,
            shortcut_info,
            set_shortcut,
            clear_shortcut,
            bubble_info,
            set_bubble,
            autostart_enabled,
            set_autostart,
            twelve_hour_clock,
            dictation,
        ])
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                platform::window_open(window.app_handle(), false);
            }
        })
        .setup(move |app| {
            platform::start(app.handle())?;
            let handle = app.handle().clone();
            let controller = Controller::spawn(move |event| on_event(&handle, event))?;
            app.manage(controller.clone());
            let handle = app.handle().clone();
            control::listen(move |command| match command {
                "toggle" => controller.run(State::toggle),
                "stop" => controller.run(State::stop),
                "cancel" => controller.run(State::cancel),
                "show" => show_window(&handle),
                "quit" => handle.exit(0),
                _ => {}
            })?;
            if !background {
                show_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            eprintln!("simplvoice: {e}");
            return ExitCode::FAILURE;
        }
    };
    app.run(|app, event| match event {
        // Closing the window leaves simplvoice running; only Quit quits.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => {
            if let Some(controller) = app.try_state::<Controller>() {
                controller.ask(State::shut_down);
            }
            control::stop();
        }
        // Opening simplvoice again from Finder or Launchpad.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_window(app),
        _ => {}
    });
    ExitCode::SUCCESS
}

fn on_event(app: &AppHandle, event: Event) {
    let sent = match event {
        Event::Status(status) => app.emit("status", status),
        Event::History(history) => app.emit("history", history),
        Event::Dictionary(entries) => app.emit("dictionary", entries),
        Event::Error(error) => app.emit("error", error),
        Event::ShowWindow => return show_window(app),
    };
    if let Err(e) = sent {
        log::warn!("telling the window: {e}");
    }
}

/// Opens the window, or brings it to the front. Closing it destroys it, so
/// a closed window takes no memory.
fn show_window(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        platform::window_open(&handle, true);
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            return;
        }
        let built = WebviewWindowBuilder::new(&handle, "main", WebviewUrl::default())
            .title("simplvoice")
            .inner_size(600.0, 760.0)
            .min_inner_size(360.0, 420.0)
            .build();
        if let Err(e) = built {
            log::error!("opening the window: {e}");
        }
    });
}

fn failed(what: &str) -> impl Fn(anyhow::Error) -> String + '_ {
    move |e| format!("Couldn't {what}: {e}")
}

// The controller.

#[tauri::command]
fn snapshot(c: Controlled) -> Snapshot {
    c.ask(|s| s.snapshot())
}

#[tauri::command]
fn set_config(c: Controlled, config: Config) {
    c.run(move |s| s.set_config(config));
}

#[tauri::command]
fn set_key(c: Controlled, name: String, key: String) {
    c.run(move |s| s.set_key(&name, &key));
}

#[tauri::command]
fn download_model(c: Controlled, id: String) {
    c.run(move |s| s.download(&id));
}

#[tauri::command]
fn delete_model(c: Controlled, id: String) {
    c.run(move |s| s.delete_model(&id));
}

#[tauri::command]
fn retranscribe(c: Controlled, at_ms: i64) {
    c.run(move |s| s.retranscribe(at_ms));
}

#[tauri::command]
fn delete_history_entry(c: Controlled, at_ms: i64) {
    c.run(move |s| s.delete_history_entry(at_ms));
}

#[tauri::command]
fn clear_history(c: Controlled) {
    c.run(State::clear_history);
}

#[tauri::command]
fn free_up_space(c: Controlled, before_ms: i64) {
    c.run(move |s| s.free_up_space(before_ms));
}

#[tauri::command]
fn export_recording(c: Controlled, at_ms: i64, path: PathBuf) -> Result {
    c.ask(move |s| s.export_recording(at_ms, &path))
        .map_err(failed("save the recording"))
}

#[tauri::command]
fn save_dictionary_entry(
    c: Controlled,
    replacing: Option<String>,
    from: String,
    to: String,
    snippet: bool,
) -> Result {
    let entry = dictionary::Entry::new(&from, &to, snippet).ok_or("Say how to write it")?;
    c.run(move |s| s.save_dictionary_entry(replacing.as_deref(), entry));
    Ok(())
}

#[tauri::command]
fn delete_dictionary_entry(c: Controlled, from: String) {
    c.run(move |s| s.delete_dictionary_entry(&from));
}

#[tauri::command]
fn import_dictionary(c: Controlled, path: PathBuf) -> Result<usize> {
    c.ask(move |s| s.import_dictionary(&path))
        .map_err(failed("import the dictionary"))
}

#[tauri::command]
fn export_dictionary(c: Controlled, path: PathBuf) -> Result {
    c.ask(move |s| s.export_dictionary(&path))
        .map_err(failed("export the dictionary"))
}

/// The recording bubble's buttons: "stop" or "cancel".
#[tauri::command]
fn dictation(c: Controlled, action: String) {
    match action.as_str() {
        "stop" => c.run(State::stop),
        "cancel" => c.run(State::cancel),
        _ => {}
    }
}

#[tauri::command]
fn copy_text(text: String) -> Result {
    clipboard::copy(&text).map_err(failed("copy the text"))
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

// The desktop. These run on the main thread, as Tauri runs commands that
// aren't async.

#[tauri::command]
fn shortcut_info() -> shortcut::Info {
    shortcut::info()
}

#[tauri::command]
fn set_shortcut(accelerator: String) -> Result<shortcut::Info> {
    shortcut::set(&accelerator).map_err(failed("set the shortcut"))?;
    Ok(shortcut::info())
}

#[tauri::command]
fn clear_shortcut() -> Result<shortcut::Info> {
    shortcut::clear().map_err(failed("remove the shortcut"))?;
    Ok(shortcut::info())
}

#[tauri::command]
fn bubble_info() -> bubble::Info {
    bubble::info()
}

#[tauri::command]
fn set_bubble(on: bool) -> Result<bubble::Info> {
    if on {
        bubble::enable()
    } else {
        bubble::disable()
    }
    .map_err(failed("change the recording bubble"))?;
    Ok(bubble::info())
}

#[tauri::command]
fn autostart_enabled() -> bool {
    autostart::enabled()
}

#[tauri::command]
fn set_autostart(on: bool) -> Result {
    autostart::set(on).map_err(failed("change start at login"))
}

#[tauri::command]
fn twelve_hour_clock() -> Option<bool> {
    platform::twelve_hour_clock()
}
