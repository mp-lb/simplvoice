# simplvoice

Voice dictation for GNOME on Wayland and macOS on Apple Silicon, local by default with optional cloud models, in Rust with Tauri (a React window) and transcribe-rs. `src-tauri/src/dictation/` stays free of desktop code, and everything a desktop does its own way goes in `src-tauri/src/platform/` (`linux/` and `macos/`, with the same names). On any other desktop (Windows, Intel Macs) the app builds and releases, but only shows a window saying it doesn't work there yet (`src-tauri/src/unsupported.rs`); `supported` in `src-tauri/build.rs` and the target dependencies in `src-tauri/Cargo.toml` say which desktops get the real app.

The app is `apps/desktop`: the UI (Vite, React) in `src/` and the Rust core in `src-tauri/`. Paths here are relative to `apps/desktop`. `README.md` describes the app, its install and how it works.

## Product boundaries

- Keep it simple: one window with three tabs. History (the default) lists past dictations, each a recording with its text, to copy again, transcribe again or save as audio; Dictionary holds words the model gets wrong (hints and replacements), with JSON import and export; Settings checks it's running, picks a local or cloud model, sets up cleanup and API keys, sets the shortcut, turns history and the bubble on or off, and starts at login. No onboarding wizard, no tray or menu bar icon (GNOME has none). On macOS it's in the Dock only while its window is open.
- A power-user tool: use any model, local or cloud. Local is the default and needs no account. Cloud transcription and LLM cleanup use the user's own API keys (in GNOME Keyring or the macOS Keychain, never the config file), and nothing leaves the computer unless the user picks a cloud option.
- On GNOME the shortcut is a custom shortcut running `simplvoice toggle`, as Wayland doesn't let apps grab keys, and the recording bubble is a GNOME Shell extension. On macOS the shortcut is registered with the system while simplvoice runs, and the bubble is a floating window (`src/Bubble.tsx`).
- Intel Macs get the "doesn't work yet" window: ONNX Runtime (through `ort`) has no build for them, so Parakeet, the default model, can't run there.

## Development

```sh
pnpm install
pnpm dev                  # run with the window served by Vite
pnpm typecheck            # type-check the UI
pnpm package:local        # unsigned installers for this computer, in `src-tauri/target/release/bundle`
scripts/install.sh        # build from source and install for this user, restarting a running instance
cargo test --release      # in apps/desktop/src-tauri, like clippy and fmt
cargo clippy --release
```

The window is built from [shadcn/ui](https://ui.shadcn.com) components (`src/components/ui`, added with `pnpm shadcn add <name>`) on Tailwind, in shadcn's Lyra style: plain and utilitarian, in IBM Plex Sans. `src/components/layout.tsx` holds the few pieces of our own (sections, rows, icon buttons, confirmations). The controller (`src-tauri/src/dictation/controller.rs`) owns all state on its own thread; commands send it closures and it sends the window events with whole views of what changed.

## Releases

ArcNet's managed workflow (`.github/workflows/release-desktop.yaml`) releases on every push to `main` that changes the app: signed and notarized macOS DMGs (Apple Silicon and Intel), Linux DEB, signed RPM and AppImage (x64 and arm64) and a Windows installer, published to `mp-lb/releases` as `simplvoice-desktop-v<version>` with the update feed in `feeds/simplvoice/`. The version is `package.json`'s with the run number added to its patch. The app updates itself from that feed (`src/updates.tsx`); builds from source have no feed. Downloads are on [mp-lb.dev](https://mp-lb.dev/projects/simplvoice). ArcNet's Linux runners lack ALSA and Vulkan's build tools, so the app's `build` script installs them there (`scripts/ci-system-deps.mjs`). Secrets and variables come from Forum through `.arcnet/arcnet.yaml`; `pnpm exec arcnet secrets sync` refreshes the snapshots.

`ort` is pinned to `2.0.0-rc.12` in `Cargo.lock`, the version transcribe-rs 0.3.12 is written for; later release candidates break its build. Don't `cargo update` it blindly.

Test dictation end to end: `simplvoice toggle`, speak, `simplvoice toggle`, then check `$XDG_RUNTIME_DIR/simplvoice/outcome.json` and the clipboard (`wl-paste`).
