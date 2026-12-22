# simplvoice

Voice dictation for Linux (GNOME on Wayland) and Macs with Apple Silicon. Press a shortcut, speak, press it again, and the text is on your clipboard. It runs locally by default; you can also use cloud models with your own API keys.

## Install

Download it from [mp-lb.dev](https://mp-lb.dev/projects/simplvoice): a DMG for Macs with Apple Silicon, or a DEB (Debian, Ubuntu), an RPM (Fedora) or an AppImage for Linux, on x64 and arm64. The window checks for updates when it opens and every hour while open. When an update has downloaded, click **Install and restart** above any tab. [Linux installation and RPM verification](https://mplb.dev/linux.html) explains how to check the signing fingerprint and decide whether to trust MAP Lab system-wide. If an older version asks twice for your password, cancel and follow the guide before retrying. There are Intel Mac and Windows downloads too, but simplvoice doesn't work there yet; they say so, and update to the real app once it does.

On a Mac, macOS asks for the microphone the first time you dictate. simplvoice keeps running after you close its window; open it again from Launchpad or Finder.

### Build from source

You need a recent stable Rust (edition 2024), Node with pnpm, and these libraries and tools: WebKitGTK 4.1 and libsoup 3 (for the window), ALSA, Vulkan headers, glslc, cmake, clang, OpenSSL headers, wl-clipboard and secret-tool (libsecret, for cloud API keys). On Fedora:

```sh
sudo dnf install webkit2gtk4.1-devel libsoup3-devel alsa-lib-devel vulkan-headers vulkan-loader-devel glslc cmake clang openssl-devel wl-clipboard libsecret
```

Then clone and install:

```sh
git clone https://github.com/mp-lb/simplvoice
cd simplvoice
scripts/install.sh
```

This puts `simplvoice` in `~/.local/bin` and a launcher in the app grid. Rerun it to update.

Then open **simplvoice** from the app grid, download a model, pick a shortcut, turn on the recording bubble and close the window. simplvoice keeps running in the background.

The window opens on **History**: past dictations, newest first, to copy again or delete. Each one keeps its recording, so you can transcribe it again (say, with a better model), save it as a WAV file, or, if transcription failed or was interrupted, transcribe it then. The top of History shows how much space recordings use (it warns you past 5 GB), and **Free up space** deletes old recordings while keeping their text. History is on by default and stays on this computer; turn it off under **Settings**.

**Dictionary** fixes words the model gets wrong. Add a word to fix its spelling and capitals ("ArcNet"), a replacement for what the model writes instead ("Arknet" → "ArcNet"), or a snippet to insert text exactly by voice ("my email address" → your email). Matches are whole words and ignore case, on every model. These rules run locally even with cleanup off. Supported cloud models such as GPT Transcribe and Scribe v3 also receive words and replacement targets as recognition hints, excluding snippets. Import and export it as JSON from the ⋮ menu: an array of `{"word": "..."}`, `{"from": "...", "to": "..."}` and `{"from": "...", "to": "...", "snippet": true}`. Importing adds to what's there and replaces entries for the same word.

## Use

```sh
simplvoice                 # open the window (starts simplvoice if needed)
simplvoice --background    # start without opening the window
simplvoice toggle          # start recording, or stop and transcribe
simplvoice stop            # stop recording and transcribe
simplvoice cancel          # cancel without copying, keeping the audio if history is on
simplvoice quit            # quit the running simplvoice
```

On Linux the shortcut is a GNOME custom shortcut that runs `simplvoice toggle`, which starts simplvoice if it isn't running. On a Mac, simplvoice registers the shortcut itself while it runs (turn on **Start at login** so it's always there); the commands above are in `simplvoice.app/Contents/MacOS/simplvoice`.

## Models

Open **Settings → Model** and type a model name or provider, such as “Scribe”, “OpenRouter” or “Local”. Use ↑ and ↓ to move, Enter to select or Esc to cancel. You can download local models here or choose **Configure cloud services** to set up an API key.

| Model | Runs on | Notes |
|---|---|---|
| Parakeet v3 (int8, default) | CPU | Fast and accurate, punctuation, 25 European languages |
| Whisper base / small (English) | GPU (Vulkan, or Metal on a Mac) | |
| Whisper large v3 turbo | GPU (Vulkan, or Metal on a Mac) | Most accurate, 99 languages |

Parakeet runs on ONNX Runtime, whose GPU path needs CUDA (the proprietary NVIDIA driver). On the CPU it's as fast as Whisper small on the GPU, so it doesn't need one. Whisper runs on whisper.cpp's Vulkan backend, which works with Mesa's NVK driver.

On Linux, models live in `~/.local/share/simplvoice/models/<id>/`, settings in `~/.config/simplvoice/config.toml` (API keys in GNOME Keyring), the dictionary in `~/.config/simplvoice/dictionary.json`, history in `~/.local/share/simplvoice/history.jsonl` with its recordings (16 kHz WAV, about 2 MB a minute) in `~/.local/share/simplvoice/recordings/`. On a Mac all of these are in `~/Library/Application Support/simplvoice/`, with API keys in the Keychain.

## Cloud models and cleanup

Everything runs locally unless you choose otherwise. Under **Settings → Cloud services** you can add your own API keys (kept in GNOME Keyring) and then:

- **Transcribe with OpenRouter**: choose a dedicated speech model such as GPT Transcribe or Scribe v3, or use audio chat with Gemini (`google/gemini-3.8-flash` by default). To try another [speech model](https://openrouter.ai/models?output_modalities=transcription), enter its ID under **Cloud services → OpenRouter → Custom speech model ID**, then select it under **Model**. Dictionary hint support varies by provider. Your audio goes to OpenRouter.
- **Transcribe with a speech-to-text API**: any OpenAI-compatible `/audio/transcriptions` endpoint, such as Groq (`whisper-large-v3-turbo`, the default) or a server on your own network. The key is optional. Your audio goes to that API.
- **Clean up with an LLM**: after transcription, local or cloud, an LLM on OpenRouter (`anthropic/claude-haiku-5.5` by default) fixes misheard words using your dictionary, plus any instructions of your own (say, British spelling). Your text goes to OpenRouter. If cleanup fails or the reply is invalid, you get the text as transcribed.

Cleanup is off by default. Turn it on under **Settings → Cleanup** to choose a level, model and instructions. Turning it off keeps those preferences. **Strict** (the default) fixes transcription errors, punctuation and capitals while keeping your words. **Correct obvious slips** also resolves clear self-corrections (“Monday, sorry, Tuesday” becomes “Tuesday”) and spoken acronyms. **Rewrite for clarity** allows rephrasing and reordering while asking the model to preserve every detail. Check important dictations, as a model can still change the meaning.

### Compare models on the same recording

Keep cleanup and the dictionary unchanged. Save a copy of the local transcript outside simplvoice. Choose a model under **Settings → Model**. Each row shows where it runs. In **History**, choose **Transcribe again** on the same entry. Each successful run replaces its text and clipboard contents, so save each result before switching models. Each cloud run sends the recording to the service and may incur a charge.

## How it works

- One binary, built with [Tauri](https://tauri.app): Rust underneath, and a window drawn with web tech (React, Tailwind and shadcn/ui, in `apps/desktop/src/`). The running instance stays open with no window, so the model stays loaded; closing the window frees its memory. `toggle`, `stop`, `cancel` and `quit` send a line to it on `$XDG_RUNTIME_DIR/simplvoice/control.sock`.
- `apps/desktop/src-tauri/src/dictation/` is dictation itself (recording, models, transcription, history, the dictionary), and knows nothing about the desktop. `src-tauri/src/platform/` is what each desktop does its own way: the clipboard, API keys, the shortcut, the bubble and start at login: GNOME on Wayland, and macOS.
- Speech recognition comes from [transcribe-rs](https://crates.io/crates/transcribe-rs), on a worker thread.
- On Linux, `$XDG_RUNTIME_DIR/simplvoice/` also holds `state`, `outcome.json` and `audio.sock` (level frames at 100 Hz).
- The recording bubble is a GNOME Shell extension (`apps/desktop/src-tauri/data/gnome-shell/simplvoice-bubble@mp-lb.dev`) that reads those files: a level meter and stop button while recording (Escape cancels without copying and keeps the recording when history is on), then the result. GNOME doesn't let apps draw overlays, so it has to live in the shell. The binary embeds its files; the Settings tab installs and enables it (it starts at the next login), and each launch updates an installed copy, which the extension hot-reloads. On a Mac the bubble is a small window of simplvoice's own that floats above the others.

## Contributing

Issues and pull requests are welcome. simplvoice is meant to stay small: one shortcut, a local model, text on the clipboard. Before opening a pull request, run:

```sh
pnpm typecheck
cd apps/desktop/src-tauri
cargo fmt
cargo clippy --release
cargo test --release
```

`pnpm dev` runs simplvoice with the window loading from Vite, so UI changes show as you save.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in simplvoice, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.
