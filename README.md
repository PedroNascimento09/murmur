<p align="center">
  <img src="docs/images/banner.png" alt="Murmur: your computer, on voice." width="100%">
</p>

<h1 align="center">Murmur</h1>

<p align="center">
  <strong>Open-source Wispr Flow + OpenAI Skydive for Windows</strong><br>
  Dictate, write at your cursor, and control your desktop with real-time voice, screen annotations, and any local or cloud model.
</p>

<p align="center">
  <a href="https://github.com/PedroNascimento09/murmur/releases/latest"><img src="https://img.shields.io/github/v/release/PedroNascimento09/murmur?style=flat-square&label=release&color=ff6b55" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-2ea3a3?style=flat-square" alt="Windows 10 and 11 x64">
  <img src="https://img.shields.io/badge/Rust-stable-ea5a2b?style=flat-square&logo=rust&logoColor=white" alt="Built in Rust">
  <img src="https://img.shields.io/badge/local--first-no%20telemetry-f5eddc?style=flat-square" alt="Local-first, no telemetry">
  <img src="https://img.shields.io/badge/BYOM-local%20%C2%B7%20cloud%20%C2%B7%20CLI-f5c542?style=flat-square" alt="Bring your own model">
  <img src="https://img.shields.io/badge/license-AGPL--3.0-f5eddc?style=flat-square" alt="License: AGPL-3.0-only">
  <a href="https://github.com/PedroNascimento09/murmur/stargazers"><img src="https://img.shields.io/github/stars/PedroNascimento09/murmur?style=flat-square&color=f5c542" alt="GitHub stars"></a>
</p>

<p align="center">
  <a href="https://github.com/PedroNascimento09/murmur/releases/latest"><strong>Download for Windows</strong></a>
  &nbsp;·&nbsp;
  <a href="#60-second-quick-start">Quick start</a>
  &nbsp;·&nbsp;
  <a href="#core-capabilities">Capabilities</a>
  &nbsp;·&nbsp;
  <a href="docs/COMMANDS.md">Commands</a>
  &nbsp;·&nbsp;
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <img src="docs/images/demo.gif" alt="Murmur in motion: Home, dictation in the island, AI Writer and the Murmur co-pilot">
</p>

> [!TIP]
> **Demo video placeholder.** Replace this note with a 30-second screen recording of a real dictation landing in an app, a "where is the Save button?" answer and a floating checklist note. Save it as `docs/images/demo.mp4` (or replace `docs/images/demo.gif`) and embed it here.

## Why This Project?

| | **Murmur** | **Wispr Flow** | **OpenAI Skydive** |
| --- | --- | --- | --- |
| Price | Free and open source (AGPL-3.0) | Paid subscription | Needs a ChatGPT Pro or Business Premium plan |
| Source code | Public | Closed | Closed |
| Platform | Windows 10 and 11 (x64) | macOS and Windows | macOS only |
| Speech recognition | On your PC (Parakeet, Whisper, Moonshine, SenseVoice) | Cloud service | Cloud voice |
| Screen access | Local accessibility tree, local OCR, optional local screen vision model, or the provider you choose | Not its focus | Live screen video streamed to ChatGPT |
| Voice dictation in any app | Yes, push-to-talk and hands-free | Yes | Not its focus |
| Acts in your apps | Yes: clicks, typing, files, PowerShell, with confirmations before risky steps | No | Yes, inside the ChatGPT app |
| Annotations on screen | Circles, arrows, labels and click-through notes | No | Yes |
| Models | Bring your own: local GGUF, Ollama / LM Studio / LocalAI, cloud APIs, CLI agents | Service default | ChatGPT models |
| Telemetry | None | Service dependent | Service dependent |

*Wispr Flow and Skydive details come from their public pages in December 2026. Features and prices change; check their sites for the current state.*

## Core Capabilities

### 1. Dictate & AI Writer

- **Dictate anywhere.** Hold or tap `Ctrl+Alt+D`, speak, and clean text lands where your cursor is. The island shows the level and live text; nothing steals focus from your app.
- **Cleanup that you control.** Filler removal, punctuation and grammar fixes, tone (formal, casual, excited), your own vocabulary, snippets, and optional model rewriting. Local rules run first; a model is used only when you enable it.
- **AI Writer at the cursor.** Say *"write a short poem"* or *"rewrite this more professionally"* and the text lands in the focused field, with no mouse move and no overlay. Turn on **Show me the draft before it lands** to review first.
- **Three delivery modes:** paste with clipboard restore, typed input, or clipboard only. Undo the last insertion with `Ctrl+Alt+Z`.

<img src="docs/images/clipboard-restore.png" alt="Paste restores your clipboard about 0.2 seconds after the target app reads it.">

### 2. Murmur Desktop Co-Pilot (Real-Time Eyes & Annotations)

Press `Ctrl+Alt+M` and speak continuously. Murmur listens, sees the screen and acts with you:

- **Silent router for screen questions.** Control questions (*"where is the Save button?"*) hit a cached accessibility tree (about 0.1 ms on a hit). Text questions run Windows OCR. Picture, colour and video questions use a local vision model on port `8178` or your vision-capable provider.
- **Always-open eyes.** DXGI Desktop Duplication captures only changed regions (0.000% CPU on a static screen), with a ring buffer for *"what was on screen two seconds ago?"* (`seconds_ago`).
- **Annotations that stay out of the way.** Circles, labels, arrows with anti-overlap placement, and floating click-through notes (`screen_note`). Annotations clear when you click the target, switch away, or say *"clear"* / *"limpa"*.
- **Acts in your apps.** Clicks, typing, scrolls, drags, window switching, fast action batches of up to 8 steps with a window guard, files with undo, and PowerShell with confirmation.
- **Smooth, safe pointer.** Every click glides along an ease-out path (about 190 ms in **Normal**, 80 ms in **Fast**) using injected input. The glide stops at once if you move the mouse yourself. Double `Esc` or *"stop"* ends a task; CLI processes run in a kill-on-close Windows job object.
- **Proactive tips.** A short help note can appear when a window shows an error or comes back. **Show tips** turns it off.

### 3. Bring Your Own Model (BYOM)

<img src="docs/images/byom-providers.png" alt="Bring your own model: on this PC, in the cloud, or through CLI agents.">

| Provider group | What Murmur does |
| --- | --- |
| Built-in local GGUF | One-click install of Qwen3, Gemma, Llama, Mistral and Phi models on a managed `llama-server` (port `8177`). Each model shows a clear label and RAM need, for example **Fast · 4 GB RAM** or **Vision + High precision · 16 GB RAM**. |
| Screen vision GGUF | A second local `llama-server` on port `8178` loads only for image or video questions and unloads after 2 idle minutes. Profiles pick by RAM: under 8 GB text only, 8–16 GB SmolVLM2, 16 GB or more Qwen2.5-VL 3B. |
| Local servers | Ollama, LM Studio and LocalAI are detected automatically. Murmur lists the models already installed on this PC as one-click buttons; when the server is off it says so in plain words. |
| Cloud APIs | OpenAI, Anthropic, Google Gemini, OpenRouter, Groq, Together AI, DeepSeek, Mistral, xAI Grok, Moonshot Kimi, Cerebras and Fireworks AI. Keys are protected by Windows, never kept in a plain config file. |
| CLI agents | `claude`, `codex`, `opencode`, `kilocode` and `gemini`. Murmur checks your `PATH` and marks the tools found with **Detected on your PC**. |

Speech is BYOM too: the Python sidecar (`engines/cascade`) or the bundled engine serves Parakeet, Whisper, Moonshine and SenseVoice models. Downloads use pinned versions and SHA-256 checksums.

<img src="docs/images/local-by-default.png" alt="Local by default: your voice goes to your PC, not the cloud.">

## 60-Second Quick Start

### Option A: install the app

1. Download **Murmur-Windows-Setup.exe** from [Releases](https://github.com/PedroNascimento09/murmur/releases/latest).
2. Run it. It installs for your user account and needs no administrator rights.
3. The welcome flow picks your microphone, a voice model and how Murmur should think. Nothing needs an account, and you can skip it.

> [!NOTE]
> The installer is not code-signed yet, so SmartScreen can warn you. Choose **More info → Run anyway**. Every release includes `SHA256SUMS.txt`.

### Option B: run from source

```sh
git clone https://github.com/PedroNascimento09/murmur.git
cd murmur
cd crates/dictate-cli/web && npm ci && npm run build && cd ../../..
cargo build --release
target/release/dictate.exe app
```

### Five things to try right now

1. **Dictate:** click into Notepad or your browser, hold `Ctrl+Alt+D`, say *"remind Ana that the release is ready"*, and release. The text lands at your cursor.
2. **Write at the cursor:** press `Ctrl+Alt+M`, say *"write a short poem about the sea"* and see the text appear in the same field.
3. **Ask about the screen:** *"where is the Save button?"* then *"circle the search bar"*. The overlay draws and clears itself when you click the target.
4. **Float a note:** *"write on screen a 4-step checklist for releasing on GitHub"*. Click the window under it freely; say *"clear"* when you are done.
5. **Take control:** move the mouse during a task to pause it, say *"open Notepad and type three fields"*, interrupt with a new rule, then say *"continue"*.

More examples and settings: [docs/COMMANDS.md](docs/COMMANDS.md). Measured numbers on this machine: [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

## Architecture

```text
┌──────────────────────────────────────────────────────────────────────┐
│                      Murmur desktop app (Tauri)                     │
│  crates/dictate-app: tray, window, island, companion dot, overlay    │
│  webview UI: Home, Dictation, Cleanup, AI Writer, Murmur, Settings   │
└───────────────┬──────────────────────────────────────────────────────┘
                │ loopback HTTP + token
┌───────────────▼──────────────────────────────────────────────────────┐
│                    dictate CLI / local server (Rust)                 │
│  crates/dictate-cli  •  /dictate, /insert, /write, /reflex, /eyes,   │
│  /eyes/events, /eyes/vision, /agent/state, /models, /settings       │
│                                                                      │
│  Dictation pipeline  ──►  local cleanup rules or optional LLM        │
│  Input delivery      ──►  SendInput, clipboard paste, undo stack     │
│  AI Writer           ──►  provider contract (BYOM)                   │
│  Screen eyes         ──►  DXGI dirty rects, ring buffer, UIA cache,  │
│                           Windows OCR, silent router                 │
│  Murmur coordinator  ──►  reflex rules, action batches,              │
│                           confirmations, task memory, overlay        │
└──────┬───────────────────────┬───────────────────────┬───────────────┘
       │                       │                       │
┌──────▼────────────┐  ┌───────▼────────────┐  ┌───────▼───────────────┐
│ Speech engine     │  │ Local model runtime│  │ Optional cloud / CLI  │
│ Python sidecar    │  │ llama-server :8177 │  │ OpenAI, Anthropic,    │
│ engines/cascade   │  │ writer GGUF        │  │ Gemini, OpenRouter…   │
│ (Parakeet/Whisper)│  │ llama-server :8178 │  │ or claude, codex,     │
│ or bundled engine │  │ screen vision GGUF │  │ opencode, kilocode    │
└───────────────────┘  └────────────────────┘  └───────────────────────┘
Local data: %APPDATA%\murmur (settings, history, notes, task.json, models)
```

- **Local by default.** In local mode, audio, transcripts and screen pixels stay on this computer.
- **No telemetry and no CDNs.** The only automatic network call is the update check to GitHub Releases.
- **Cloud and CLI are opt-in.** Screen context goes to a cloud provider only when you choose that provider.

## Screenshots

| Home | Dictation | AI Writer |
| --- | --- | --- |
| ![Home](docs/images/screenshot-home.png) | ![Dictation](docs/images/screenshot-dictation.png) | ![AI Writer](docs/images/screenshot-ai-writer.png) |
| **Murmur** | **Cleanup** | **History** |
| ![Murmur](docs/images/screenshot-murmur.png) | ![Cleanup](docs/images/screenshot-cleanup.png) | ![History](docs/images/screenshot-history.png) |

<p align="center">
  <img src="docs/images/island-options.png" height="72" alt="Murmur island: Start, language, mode and settings, shown without taking focus">
  &nbsp;&nbsp;
  <img src="docs/images/island-listening.png" height="72" alt="Murmur island listening">
</p>

## Install

1. Download **[Murmur-Windows-Setup.exe](https://github.com/PedroNascimento09/murmur/releases/latest)** from Releases.
2. Run it. The installer is per-user and needs no administrator rights.
3. On first run, the welcome flow picks a microphone, a voice model and how AI Writer and Murmur think. You can skip it and finish later in **Settings → Health check**.

Requirements: Windows 10 or 11 x64 with the WebView2 Runtime (included in Windows 11 and most Windows 10 installs).

## Build from Source

Requirements: Windows 10/11 x64 with WebView2, Rust stable (1.85 or newer), Node 24 for the web bundle, and Python 3.11+ for the speech sidecar.

```sh
cd crates/dictate-cli/web
npm ci
npm run build
cd ../../..
cargo build --release
target/release/dictate.exe app
```

For dictation from a source checkout, install a voice model from the Dictation page or from a terminal:

```sh
engines/cascade/.venv/Scripts/python.exe engines/cascade/scripts/setup_models.py --stt parakeet
```

Checks (the same ones CI runs):

```sh
cd crates/dictate-cli/web && npm run build && npm test
cd ../../..
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Python sidecar tests live in `engines/cascade/tests` and need `pytest`.

## Releases and Updates

Tagging `v<version>` runs `.github/workflows/release.yml`, which builds and publishes:

| Asset | Purpose |
| --- | --- |
| `Murmur-Windows-Setup.exe` | Windows installer for a new install (per-user, no admin rights). |
| `dictate-windows.zip` | In-app update archive with `dictate.exe`, `dictate-app.exe`, `dictate-engine` and `WebView2Loader.dll`. |
| `SHA256SUMS.txt` | SHA-256 checksums for both downloads. |

The app checks GitHub Releases at start and from **Settings → Check for updates**. It shows the new version with its release notes and installs only after you press **Update now** and then **Restart Murmur**. Verify assets with `gh attestation verify Murmur-Windows-Setup.exe --repo PedroNascimento09/murmur`. The installer is not code-signed yet; see [docs/ROADMAP.md](docs/ROADMAP.md).

## Documentation

- [Commands and setup](docs/COMMANDS.md): tools, providers, settings and examples.
- [Keyboard shortcuts](docs/KEYBOARD-SHORTCUTS.md) and [FAQ](docs/FAQ.md).
- [Troubleshooting](docs/TROUBLESHOOTING.md): SmartScreen, microphone, paste blocks, provider setup, uninstall, portable mode.
- [Benchmarks](docs/BENCHMARKS.md): measured speech and screen numbers on the test machine.
- [Roadmap](docs/ROADMAP.md) and [all docs](docs/index.md).

## Layout

- `crates/dictate-cli` — engine, CLI, local HTTP API, screen eyes and the embedded web UI (`web/`).
- `crates/dictate-app` — Tauri shell, tray, island, companion, overlay and permissions.
- `crates/dictate-core` — settings, secrets and platform helpers.
- `engines/cascade` — Python speech sidecar (sherpa-onnx, faster-whisper, Silero VAD).
- `catalog/models.json` — model catalogue data.
- `docs/` — guides, benchmarks and images.

## Credits

- Clipboard paste receipt design adapted from [Handy](https://github.com/cjpais/Handy) (MIT). See [NOTICE](NOTICE).
- Speech recognition builds on [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [faster-whisper](https://github.com/SYSTRAN/faster-whisper) and [Silero VAD](https://github.com/snakers4/silero-vad).
- Desktop shell built with [Tauri](https://tauri.app).

## Contribute

- [CONTRIBUTING.md](CONTRIBUTING.md) — set up, run checks, open a pull request.
- [CHANGELOG.md](CHANGELOG.md), [SECURITY.md](SECURITY.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## License

AGPL-3.0-only. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Source files carry SPDX headers.

<p align="center"><sub>If Murmur is useful to you, a star helps other Windows users find it.</sub></p>
