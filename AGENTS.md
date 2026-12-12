# simplvoice

Voice dictation for GNOME on Wayland, local by default with optional cloud models, in Rust (GTK 4 + libadwaita, transcribe-rs). `README.md` describes the app, its install and how it works.

## Product boundaries

- Keep it simple: one window with three tabs. History (the default) lists past dictations, each a recording with its text, to copy again, transcribe again or save as audio; Dictionary holds words the model gets wrong (hints and replacements), with JSON import and export; Settings checks it's running, picks a local or cloud model, sets up cleanup and API keys, sets the shortcut, turns history and the bubble on or off, and starts at login. No onboarding wizard, no tray icon (GNOME has none).
- A power-user tool: use any model, local or cloud. Local is the default and needs no account. Cloud transcription and LLM cleanup use the user's own API keys (in GNOME Keyring, never the config file), and nothing leaves the computer unless the user picks a cloud option.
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
