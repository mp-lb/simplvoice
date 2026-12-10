# simplvoice

Local voice dictation for Linux (GNOME on Wayland). Press a shortcut, speak, press it again, and the text is on your clipboard. Speech never leaves your computer.

## Install

Needs Rust and the build dependencies in ws-setup (`rust`, `build-tools` and `desktop-dev-libs` layers): GTK 4, libadwaita, ALSA, Vulkan headers, glslc, cmake, clang and OpenSSL headers. Output uses `wl-copy` (wl-clipboard).

```sh
scripts/install.sh
```

Then open **simplvoice** from the app grid, download a model, pick a shortcut, turn on the recording bubble and close the window. simplvoice keeps running in the background.

## Use

```sh
simplvoice                 # open settings (starts simplvoice if needed)
simplvoice --background    # start without opening settings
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

Models live in `~/.local/share/simplvoice/models/<id>/`, settings in `~/.config/simplvoice/config.toml`.

## How it works

- One binary. The running instance is a GApplication (`dev.mp_lb.Simplvoice`) that holds itself open with no window, so the model stays loaded. `toggle`, `stop` and `cancel` call its actions over D-Bus.
- Speech recognition comes from [transcribe-rs](https://crates.io/crates/transcribe-rs), on a worker thread.
- `$XDG_RUNTIME_DIR/simplvoice/` holds `state`, `outcome.json` and `audio.sock` (level frames at 100 Hz).
- The recording bubble is a GNOME Shell extension (`data/gnome-shell/simplvoice-bubble@mp-lb.dev`) that reads those files: a level meter and stop button while recording (Escape cancels), then the result. GNOME doesn't let apps draw overlays, so it has to live in the shell. The binary embeds its files; the settings window installs and enables it (it starts at the next login), and each launch updates an installed copy, which the extension hot-reloads.
