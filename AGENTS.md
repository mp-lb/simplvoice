# simplvoice

Local voice dictation for GNOME on Wayland, in Rust (GTK 4 + libadwaita, transcribe-rs). `README.md` describes the app, its install and how it works.

## Product boundaries

- Keep it simple: a settings window to check it's running, get a model, set the shortcut and start at login. No onboarding wizard, no tray icon (GNOME has none).
- Speech stays on the computer. No cloud transcription.
- The shortcut is a GNOME custom shortcut running `simplvoice toggle`. Wayland doesn't let apps grab keys.

## Development

```sh
cargo build --release
cargo test --release
cargo clippy --release
scripts/install.sh        # install for this user and restart a running instance
```

`ort` is pinned to `2.0.0-rc.12` in `Cargo.lock`, the version transcribe-rs 0.3.12 is written for; later release candidates break its build. Don't `cargo update` it blindly.

Test dictation end to end: `simplvoice toggle`, speak, `simplvoice toggle`, then check `$XDG_RUNTIME_DIR/simplvoice/outcome.json` and the clipboard (`wl-paste`).
