# simplvoice

Local voice dictation for Linux (GNOME on Wayland). Press a shortcut, speak, press it again, and the text is on your clipboard. Speech never leaves your computer.

## Install

simplvoice builds from source. You need a recent stable Rust (edition 2024) and these libraries and tools: GTK 4, libadwaita, ALSA, Vulkan headers, glslc, cmake, clang, OpenSSL headers and wl-clipboard. On Fedora:

```sh
sudo dnf install gtk4-devel libadwaita-devel alsa-lib-devel vulkan-headers vulkan-loader-devel glslc cmake clang openssl-devel wl-clipboard
```

Then clone and install:

```sh
git clone https://github.com/mp-lb/simplvoice
cd simplvoice
scripts/install.sh
```

This puts `simplvoice` in `~/.local/bin` and a launcher in the app grid. Rerun it to update.

Then open **simplvoice** from the app grid, download a model, pick a shortcut, turn on the recording bubble and close the window. simplvoice keeps running in the background.

The window opens on **History**: past dictations, newest first, to copy again or delete. History is on by default and stays on this computer; turn it off under **Settings**.

**Dictionary** fixes words the model gets wrong. Add a word to fix its spelling and capitals ("ArcNet"), a replacement for what the model writes instead ("Arknet" → "ArcNet"), or a snippet to insert text exactly by voice ("my email address" → your email). Matches are whole words and ignore case, on every model. Whisper models also get the words as hints while they listen, so they recognise them in the first place; Parakeet can't take hints. Import and export it as JSON from the ⋮ menu: an array of `{"word": "..."}`, `{"from": "...", "to": "..."}` and `{"from": "...", "to": "...", "snippet": true}`. Importing adds to what's there and replaces entries for the same word.

## Use

```sh
simplvoice                 # open the window (starts simplvoice if needed)
simplvoice --background    # start without opening the window
simplvoice toggle          # start recording, or stop and transcribe
simplvoice stop            # stop recording and transcribe
simplvoice cancel          # stop without transcribing
```

The shortcut is a GNOME custom shortcut that runs `simplvoice toggle`. `toggle` starts simplvoice if it isn't running.

## Models

| Model | Runs on | Notes |
|---|---|---|
| Parakeet v3 (int8, default) | CPU | Fast and accurate, punctuation, 25 European languages |
| Whisper base / small (English) | GPU (Vulkan) | |
| Whisper large v3 turbo | GPU (Vulkan) | Most accurate, 99 languages |

Parakeet runs on ONNX Runtime, whose GPU path needs CUDA (the proprietary NVIDIA driver). On the CPU it's as fast as Whisper small on the GPU, so it doesn't need one. Whisper runs on whisper.cpp's Vulkan backend, which works with Mesa's NVK driver.

Models live in `~/.local/share/simplvoice/models/<id>/`, settings in `~/.config/simplvoice/config.toml`, the dictionary in `~/.config/simplvoice/dictionary.json`, history in `~/.local/share/simplvoice/history.jsonl`.

## How it works

- One binary. The running instance is a GApplication (`dev.mp_lb.Simplvoice`) that holds itself open with no window, so the model stays loaded. `toggle`, `stop` and `cancel` call its actions over D-Bus.
- Speech recognition comes from [transcribe-rs](https://crates.io/crates/transcribe-rs), on a worker thread.
- `$XDG_RUNTIME_DIR/simplvoice/` holds `state`, `outcome.json` and `audio.sock` (level frames at 100 Hz).
- The recording bubble is a GNOME Shell extension (`data/gnome-shell/simplvoice-bubble@mp-lb.dev`) that reads those files: a level meter and stop button while recording (Escape cancels), then the result. GNOME doesn't let apps draw overlays, so it has to live in the shell. The binary embeds its files; the Settings tab installs and enables it (it starts at the next login), and each launch updates an installed copy, which the extension hot-reloads.

## Contributing

Issues and pull requests are welcome. simplvoice is meant to stay small: one shortcut, a local model, text on the clipboard. Before opening a pull request, run:

```sh
cargo fmt
cargo clippy --release
cargo test --release
```

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in simplvoice, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.
