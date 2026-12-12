# simplvoice

Voice dictation for GNOME on Wayland, local by default with optional cloud models, in Rust with Tauri (a React window in `ui/`) and transcribe-rs. Linux only for now, but built to add macOS later: `src/dictation/` stays free of desktop code, and everything a desktop does its own way goes in `src/platform/`. `README.md` describes the app, its install and how it works.

## Product boundaries

- Keep it simple: one window with three tabs. History (the default) lists past dictations, each a recording with its text, to copy again, transcribe again or save as audio; Dictionary holds words the model gets wrong (hints and replacements), with JSON import and export; Settings checks it's running, picks a local or cloud model, sets up cleanup and API keys, sets the shortcut, turns history and the bubble on or off, and starts at login. No onboarding wizard, no tray icon (GNOME has none).
- A power-user tool: use any model, local or cloud. Local is the default and needs no account. Cloud transcription and LLM cleanup use the user's own API keys (in GNOME Keyring, never the config file), and nothing leaves the computer unless the user picks a cloud option.
- The shortcut is a GNOME custom shortcut running `simplvoice toggle`. Wayland doesn't let apps grab keys.

## Development

```sh
pnpm install
pnpm dev                  # run with the window served by Vite
pnpm build                # release binary in target/release (plain cargo build serves the dev server)
cargo test --release
cargo clippy --release
pnpm check                # type-check the UI
scripts/install.sh        # install for this user and restart a running instance
```

The window follows libadwaita's look (boxed lists, switches, dialogs) in plain CSS (`ui/src/styles.css`), with no UI library. The controller (`src/dictation/controller.rs`) owns all state on its own thread; commands send it closures and it sends the window events with whole views of what changed.

`ort` is pinned to `2.0.0-rc.12` in `Cargo.lock`, the version transcribe-rs 0.3.12 is written for; later release candidates break its build. Don't `cargo update` it blindly.

Test dictation end to end: `simplvoice toggle`, speak, `simplvoice toggle`, then check `$XDG_RUNTIME_DIR/simplvoice/outcome.json` and the clipboard (`wl-paste`).
