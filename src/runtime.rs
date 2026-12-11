//! Files in $XDG_RUNTIME_DIR/simplvoice that other programs (the recording
//! bubble) read: `state` (idle, recording, transcribing), `outcome.json` (how
//! the last dictation ended) and `audio.sock` (16-byte level frames at
//! 100 Hz, the peak level in dBFS as a little-endian f32 at byte 12).
//! The same layout Voxtype uses, so the bubble works with either.

use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Runtime {
    dir: PathBuf,
    clients: Arc<Mutex<Vec<UnixStream>>>,
}

impl Runtime {
    pub fn start() -> anyhow::Result<Self> {
        let dir = gtk::glib::user_runtime_dir().join("simplvoice");
        std::fs::create_dir_all(&dir)?;
        let socket = dir.join("audio.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        let clients = Arc::new(Mutex::new(Vec::new()));
        let accepted = clients.clone();
        std::thread::Builder::new()
            .name("level-socket".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = stream.set_nonblocking(true);
                    accepted.lock().unwrap().push(stream);
                }
            })?;
        let runtime = Self { dir, clients };
        runtime.set_state("idle");
        Ok(runtime)
    }

    pub fn set_state(&self, state: &str) {
        self.write("state", state);
    }

    /// Records how a dictation ended: ok, no_speech, error or output_failed.
    pub fn set_outcome(&self, outcome: &str) {
        let at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        self.write(
            "outcome.json",
            &serde_json::json!({ "outcome": outcome, "at_ms": at_ms }).to_string(),
        );
    }

    /// A callback for the recorder that sends each level to every client.
    pub fn level_sender(&self) -> crate::recorder::LevelFn {
        let clients = self.clients.clone();
        Box::new(move |peak_db| {
            let mut frame = [0u8; 16];
            frame[12..].copy_from_slice(&peak_db.to_le_bytes());
            clients
                .lock()
                .unwrap()
                .retain_mut(|c| c.write_all(&frame).is_ok());
        })
    }

    /// Removes the files, which tells readers simplvoice isn't running.
    pub fn stop(&self) {
        for name in ["state", "outcome.json", "audio.sock"] {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
    }

    fn write(&self, name: &str, contents: &str) {
        // Write then rename, so readers never see a half-written file.
        let tmp = self.dir.join(format!(".{name}.tmp"));
        if let Err(e) =
            std::fs::write(&tmp, contents).and_then(|_| std::fs::rename(&tmp, self.dir.join(name)))
        {
            log::warn!("writing {name}: {e}");
        }
    }
}
