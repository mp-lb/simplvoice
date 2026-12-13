//! One simplvoice runs at a time, and it takes commands on control.sock in
//! the runtime folder: one line each, "toggle", "stop", "cancel", "show",
//! "quit" or "ping" (which does nothing), answered with "ok". `simplvoice toggle` and
//! a second launch send theirs there and exit.

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

fn socket() -> PathBuf {
    crate::platform::runtime_dir().join("control.sock")
}

/// Sends `command` to the running simplvoice. False if none is running.
pub fn send(command: &str) -> std::io::Result<bool> {
    let mut stream = match UnixStream::connect(socket()) {
        Ok(stream) => stream,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            return Ok(false);
        }
        Err(e) => return Err(e),
    };
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    writeln!(stream, "{command}")?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    Ok(true)
}

/// `simplvoice toggle` and friends: sends the command, starting simplvoice
/// in the background first if it isn't running.
pub fn remote(command: &str) -> ExitCode {
    match try_remote(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("simplvoice {command}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn try_remote(command: &str) -> anyhow::Result<()> {
    if send(command)? {
        return Ok(());
    }
    start_in_background()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !send(command)? {
        anyhow::ensure!(Instant::now() < deadline, "simplvoice didn't start");
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// `simplvoice quit`: fails if simplvoice isn't running.
pub fn quit() -> ExitCode {
    match send("quit") {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("simplvoice isn't running");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("simplvoice quit: {e}");
            ExitCode::FAILURE
        }
    }
}

fn start_in_background() -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    Command::new(crate::platform::program()?)
        .arg("--background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

/// Takes commands until simplvoice quits, calling `handle` with each.
pub fn listen(handle: impl Fn(&str) + Send + 'static) -> anyhow::Result<()> {
    let path = socket();
    std::fs::create_dir_all(path.parent().unwrap())?;
    // A socket left by a simplvoice that crashed. Nothing answers on it, or
    // we wouldn't be starting.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    std::thread::Builder::new()
        .name("control".into())
        .spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_ok() {
                    handle(line.trim());
                    let _ = writeln!(stream, "ok");
                }
            }
        })?;
    Ok(())
}

/// Removes the socket, as simplvoice quits.
pub fn stop() {
    let _ = std::fs::remove_file(socket());
}
