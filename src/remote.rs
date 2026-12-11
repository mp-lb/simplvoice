//! `simplvoice toggle` and friends: run an action in the running instance
//! over D-Bus (GApplication exports its actions), starting it in the
//! background first if it isn't running.

use gtk::gio;
use gtk::glib::{self, Variant, prelude::ToVariant};
use std::collections::HashMap;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use crate::APP_ID;

fn object_path() -> String {
    format!("/{}", APP_ID.replace('.', "/"))
}

pub fn send(action: &str) -> ExitCode {
    match try_send(action) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("simplvoice {action}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn try_send(action: &str) -> anyhow::Result<()> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    if !has_owner(&bus)? {
        start_daemon()?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while !has_owner(&bus)? {
            anyhow::ensure!(Instant::now() < deadline, "simplvoice didn't start");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let params = (
        action,
        Vec::<Variant>::new(),
        HashMap::<String, Variant>::new(),
    )
        .to_variant();
    bus.call_sync(
        Some(APP_ID),
        &object_path(),
        "org.freedesktop.Application",
        "ActivateAction",
        Some(&params),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )?;
    Ok(())
}

fn has_owner(bus: &gio::DBusConnection) -> anyhow::Result<bool> {
    let reply = bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(APP_ID,).to_variant()),
        Some(glib::VariantTy::new("(b)").unwrap()),
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    )?;
    Ok(reply.get::<(bool,)>().map(|(b,)| b).unwrap_or(false))
}

fn start_daemon() -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    Command::new(std::env::current_exe()?)
        .arg("--background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}
