<p align="center">
  <img src="docs/images/banner.png" alt="Murmur: Your computer, on voice." width="100%">
</p>

<p align="center">
  <a href="https://github.com/PedroNascimento09/murmur/releases/latest"><img src="https://img.shields.io/github/v/release/PedroNascimento09/murmur?style=flat-square&label=release&color=ff6b55" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-2ea3a3?style=flat-square" alt="Platform: Windows 10 and 11 x64">
  <img src="https://img.shields.io/badge/speech-on--device-f5eddc?style=flat-square" alt="Speech runs on your PC">
  <img src="https://img.shields.io/badge/license-AGPL--3.0-f5eddc?style=flat-square" alt="License: AGPL-3.0-only">
  <a href="https://github.com/PedroNascimento09/murmur/stargazers"><img src="https://img.shields.io/github/stars/PedroNascimento09/murmur?style=flat-square&color=f5c542" alt="GitHub stars"></a>
</p>

<h3 align="center">Your computer, on voice.</h3>

<p align="center">
  Murmur is the <strong>open-source Skydive alternative for Windows</strong>: fast voice dictation in any app, an AI Writer at your cursor,<br>
  and a desktop co-pilot that reads your screen and acts with you. Speech runs on your PC. You bring the model. No telemetry, ever.
</p>

<p align="center">
  <a href="https://github.com/PedroNascimento09/murmur/releases/latest"><strong>Download for Windows</strong></a>
  &nbsp;·&nbsp;
  <a href="docs/COMMANDS.md">Commands and setup</a>
  &nbsp;·&nbsp;
  <a href="#build-from-source">Build from source</a>
</p>

<img src="docs/images/demo.gif" alt="Murmur Home, Dictation, AI Writer and the island listening, in order">

<img src="docs/images/install-steps-dark.png" alt="Install: Download, Run it, Dictate.">

<img src="docs/images/screenshot-home.png" alt="Murmur Home: one big Dictate control, Murmur shortcut, quick note and recent dictations">

<details>
<summary><strong>Contents</strong></summary>

- [Two voices, one app](#two-voices-one-app)
- [Why Murmur](#why-murmur)
- [Install](#install)
- [Dictation and AI Writer](#dictation-and-ai-writer)
- [Murmur Desktop Co-Pilot](#murmur-desktop-co-pilot)
- [Bring your own model](#bring-your-own-model)
- [Security and privacy](#security-and-privacy)
- [Architecture](#architecture)
- [Screenshots](#screenshots)
- [Build from source](#build-from-source)
- [Releases and updates](#releases-and-updates)
- [FAQ](#faq)
- [Troubleshooting](#troubleshooting)
- [Contribute](#contribute)
- [Credits](#credits)
- [License](#license)

</details>

## Two voices, one app

**Dictate** gets your words into any app, at the speed you talk. Hold or tap a shortcut, speak, and clean text lands where your cursor is. **Murmur** is the co-pilot: say what you want done, and it works the app in front of you, on your screen, with your confirmation before anything risky.

| Dictation, cleanup and AI Writer | Murmur desktop co-pilot |
| --- | --- |
| Dictation page: voice model and language | Murmur page: co-pilot dot and task memory |
| AI Writer page: provider and try-it box | Cleanup page: fillers, grammar, tone |

<p align="center">
  <img src="docs/images/island-options.png" height="72" alt="Murmur island: Start, language, mode and settings, shown without taking focus">
  &nbsp;&nbsp;
  <img src="docs/images/island-listening.png" height="72" alt="Murmur island listening">
</p>

## Why Murmur

- **Skydive, but on Windows and yours.** OpenAI's Skydive lives inside the ChatGPT app for macOS, needs a ChatGPT Pro or Business plan, and streams a live view of your screen to the cloud. Murmur runs on Windows 10 and 11, is free and open source, and in local mode your voice and screen stay on your PC.
- **Speech on your computer.** Parakeet, Whisper, Moonshine and SenseVoice models run locally through the bundled engine or the Python sidecar. With a local model or local server, audio and transcripts never leave the machine.
- **Bring your own model.** Run a local GGUF, Ollama, LM Studio or LocalAI, or connect OpenAI, Anthropic, Gemini, OpenRouter, Groq, Mistral and more. Your keys are stored through Windows protection, never in a plain settings file.
- **Safe by design.** Murmur asks before destructive or unnamed actions, stops when you touch the mouse or keyboard, and its overlay is click-through and never takes focus.
- **No telemetry.** No analytics, no crash reporting, no remote fonts, no CDNs. The only automatic network call is the update check to GitHub Releases.

<img src="docs/images/local-by-default.png" alt="Local by default: your voice goes to your PC, not the cloud.">

### How it compares

| | **Murmur** | ChatGPT Skydive |
| --- | --- | --- |
| Platform | Windows 10 and 11 (x64) | macOS only |
| Cost | Free and open source (AGPL-3.0) | ChatGPT Pro or Business Premium plan |
| Speech recognition | On your PC | Cloud |
| Screen access | Local model or the provider you choose; confirmations before actions | Live screen video streamed to ChatGPT |
| Voice dictation in any app | Yes, push-to-talk and hands-free | Not its focus |
| Models | Bring your own: local GGUF, Ollama/LM Studio/LocalAI, cloud APIs, CLI agents | ChatGPT models |
| Source code | Public, AGPL-3.0 | Closed |

*Skydive details from OpenAI's public help pages, December 2026.*

## Install

1. Download **[Murmur-Windows-Setup.exe](https://github.com/PedroNascimento09/murmur/releases/latest)** from Releases.
2. Run it. The installer is per-user, so it does not need administrator rights.
3. On first run, the welcome flow asks for a microphone, a voice model, and how AI Writer and Murmur should think. You can skip it and finish later in **Settings → Health check**.

Requirements: Windows 10 or 11 x64 with the WebView2 Runtime (included in Windows 11 and most Windows 10 installs).

> [!NOTE]
> Installers are not code-signed yet, so Windows SmartScreen can show a warning. Choose **More info → Run anyway** to continue. Every release ships `SHA256SUMS.txt` so you can verify the download.

## Dictation and AI Writer

**Dictation** lives on the Dictation page and in the island. Hold or tap the dictation shortcut (`Ctrl+Alt+D` by default), speak, and the text lands in the focused window.

- Push-to-talk and hands-free recording.
- Three delivery modes: **Paste** (the clipboard is restored right after the target app reads the text), **Type** (for apps where paste is blocked), and **Clipboard** (`Ctrl+V` yourself).
- Undo of the last insertion, history, notes, and live captions.
- **Cleanup**: filler removal, grammar and punctuation correction, tone (formal, casual, excited), a personal vocabulary, snippets, and optional model-backed rewriting. Local deterministic rules run first; a configured local or cloud model is used only when you enable it.

<img src="docs/images/clipboard-restore.png" alt="Paste restores your clipboard about 0.2 seconds after the target app reads it.">

**AI Writer** writes at the cursor. Start Murmur listening in any app (`Ctrl+Alt+M` by default) and ask for text: *"write a short poem about the sea"*, *"rewrite this in a formal tone"*, *"translate this to English"* or *"reply to this email"*.

- The current selection and window context are read for the request.
- Your configured provider generates the result.
- The result lands in the focused field of the original window using the dictation delivery mode, without opening menus or moving the mouse.
- If focus changed, or **Show me the draft before it lands** is on, the draft waits in the companion card until you press **Confirm**.
- Requests that need clicks, typing into other apps, files or commands are handled by the Murmur co-pilot, not as a text draft.

## Murmur Desktop Co-Pilot

Press the Murmur shortcut (`Ctrl+Alt+M`), or show the companion dot, and speak continuously. Murmur:

- **Listens and acts.** It keeps listening and sends a request when you pause. The companion dot shows **Listening**, **Generating**, **Acting** and **Needs a look**.
- **Reflexes without a model.** A local reflex layer handles quick voice rules (pause, resume, stop, key answers, short reflexive captions) instantly.
- **Sees your screen.** A Windows accessibility tree finds controls, windows and web content, with numbered controls (`#1`, `#2`, ...) and action batches for clicking, typing, pressing keys, scrolling, dragging and focusing windows.
- **Uses vision and OCR on demand** when a request needs it (`read_screen`, `inspect_screen`); text-only models get OCR lines with control positions.
- **Draws on screen.** Circles, pointer highlights and floating click-through notes (`screen_note`) appear in a separate overlay that never takes focus.
- **Remembers tasks.** Task memory lets **Continue** pick a task back up where it stopped.
- **Stops when you do.** It interrupts a running task when the window changes, when you press Esc or close the dot, or when you stop input. Destructive or unnamed actions (`write_file`, `run_command`, closing unnamed windows, destructive clicks) wait for your confirmation. When a task ends, errors, is declined or is stopped, control returns to you.

## Bring your own model

<img src="docs/images/byom-providers.png" alt="Bring your own model: on your PC, in the cloud, or CLI agents.">

Every reasoning request goes through one provider contract (`AgentProvider`), whether the model lives in a local GGUF file, a local OpenAI-compatible server, a cloud API or an external CLI agent.

| Provider group | How it is used |
| --- | --- |
| Built-in local GGUF | Downloadable Qwen3, Gemma, Llama, Mistral and Phi models run with a managed `llama-server` on loopback. Pick one on the AI Writer page or during first-run setup. |
| Local OpenAI-compatible servers | Ollama (`http://127.0.0.1:11434/v1`), LM Studio (`http://127.0.0.1:1234/v1`), LocalAI (`http://127.0.0.1:8080/v1`) and a custom address. Murmur discovers running local servers and their models. |
| Cloud APIs | OpenAI, OpenRouter, Groq, Together AI, DeepSeek, Mistral, xAI, Moonshot Kimi, Cerebras, Fireworks AI, Anthropic and Google Gemini. A key is needed for the provider you pick. |
| External CLI agents | `claude`, `codex`, `opencode`, `kilocode` and `gemini`, when installed on this computer. |

Speech recognition is bring-your-own too: the Python sidecar (`engines/cascade`, using sherpa-onnx, faster-whisper, Silero VAD and related runtimes) or the bundled engine serves Parakeet, Whisper, Moonshine and SenseVoice models. Model downloads use pinned versions and SHA-256 checksums; a mismatching file is removed.

## Security and privacy

- **Local by default.** Speech recognition runs on this computer. With a local model or local server, audio, transcripts and prompts stay on the PC.
- **No telemetry or hidden network calls.** The only automatic network call is the update check to GitHub Releases when the app starts. Model and runtime downloads start only when you ask for them.
- **Cloud and CLI are opt-in.** A request goes to a cloud provider only when you configure that provider and use it. Screen context, selections and clipboard text go only to the provider you chose.
- **Keys are protected.** Murmur keys live in Windows Credential Manager; provider keys are encrypted for your Windows account and are never written to the settings file.
- **Local data stays local.** Settings, history, notes, task memory and models live in `%APPDATA%\murmur` (or `dictate-data` beside the executable in a portable layout). History and notes can be deleted from the app.
- **Clean delivery.** Dictated text is copied with privacy markers so it stays out of the Windows clipboard history, cloud clipboard sync and clipboard monitors, and your earlier clipboard content is restored right after paste.

## Architecture

```text
┌──────────────────────────────────────────────────────────────────────┐
│                        Murmur desktop app (Tauri)                   │
│  crates/dictate-app: tray, window, island, companion dot, overlay    │
│  webview UI: hub, Dictation, Cleanup, AI Writer, Murmur, Settings    │
└───────────────┬──────────────────────────────────────────────────────┘
                │ loopback HTTP + token
┌───────────────▼──────────────────────────────────────────────────────┐
│                    dictate CLI / local server (Rust)                 │
│  crates/dictate-cli  •  routes: /dictate, /insert, /write, /reflex,  │
│  /agent/state, /api/diagnostics, /command, /models, /settings        │
│                                                                      │
│  Dictation pipeline  ──►  Cleanup rules / optional LLM               │
│  Input delivery      ──►  SendInput, clipboard paste, undo stack     │
│  AI Writer           ──►  provider contract (BYOM)                   │
│  Murmur coordinator  ──►  reflex rules, screen/OCR, accessibility    │
│                           tree, action batches, confirmations,       │
│                           task memory, overlay annotations           │
└──────┬───────────────────────┬───────────────────────┬───────────────┘
       │                       │                       │
┌──────▼────────────┐  ┌───────▼────────────┐  ┌───────▼───────────────┐
│ Speech engine     │  │ Local LLM runtime  │  │ Optional cloud / CLI   │
│ Python sidecar    │  │ llama-server with  │  │ OpenAI, Anthropic,     │
│ engines/cascade   │  │ GGUF models, or    │  │ Gemini, OpenRouter,    │
│ (Parakeet/Whisper)│  │ Ollama/LM Studio/  │  │ Groq, ... or claude,   │
│ or bundled engine │  │ LocalAI            │  │ codex, opencode, ...   │
└───────────────────┘  └────────────────────┘  └───────────────────────┘
Local data: %APPDATA%\murmur (settings, history, notes, task.json, models)
```

## Screenshots

| Page | What you see |
| --- | --- |
| ![Dictation](docs/images/screenshot-dictation.png) | Voice model, language, insert method. |
| ![Cleanup](docs/images/screenshot-cleanup.png) | Fillers, grammar, tone, vocabulary, snippets. |
| ![AI Writer](docs/images/screenshot-ai-writer.png) | Provider, try-it box, insert at cursor. |
| ![Murmur](docs/images/screenshot-murmur.png) | Co-pilot dot, position, task memory. |
| ![History](docs/images/screenshot-history.png) | Past dictations with app and latency. |

## Build from source

Requirements:

- Windows 10/11 x64 with the WebView2 Runtime.
- Rust 1.85 or newer (`rustup` stable toolchain).
- Node 24 for the web bundle.
- Python 3.11+ for the speech sidecar (needed to run or download speech models from a source checkout).

```sh
cd crates/dictate-cli/web
npm ci
npm run build
cd ../../..
cargo build
target/debug/dictate.exe app
```

`dictate app` starts the engine on loopback and opens the Murmur window. For dictation from source, install a voice model from the Dictation page or from a terminal:

```sh
engines/cascade/.venv/Scripts/python.exe engines/cascade/scripts/setup_models.py --stt parakeet
```

Build a release binary with `cargo build --release` (or `cargo tauri build` from `crates/dictate-app` if the Tauri CLI is installed).

### Checks

```sh
cd crates/dictate-cli/web && npm run build && npm test
cd ../../..
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The same checks run in `.github/workflows/ci.yml`. Python sidecar tests live in `engines/cascade/tests` and need `pytest` installed in the sidecar environment.

## Releases and updates

Tagging a version as `v<version>` runs `.github/workflows/release.yml`, which builds and publishes:

| Asset | Purpose |
| --- | --- |
| `Murmur-Windows-Setup.exe` | Windows installer for a new install (per-user, no admin rights). |
| `dictate-windows.zip` | In-app update archive with `dictate.exe`, `dictate-app.exe`, the `dictate-engine` folder and `WebView2Loader.dll`. |
| `SHA256SUMS.txt` | SHA-256 checksums for the setup and the update archive. |

An installed app checks GitHub Releases when it starts, and from **Settings → Check for updates**. It shows the new version with its release notes and installs only after you press **Update now** and then **Restart Murmur**. It verifies the downloaded zip against `SHA256SUMS.txt`, stages it, and replaces the installed files.

Every release also gets a build provenance attestation from GitHub. To verify a downloaded asset:

```sh
gh attestation verify Murmur-Windows-Setup.exe --repo PedroNascimento09/murmur
```

The installer is not code-signed yet. See [docs/ROADMAP.md](docs/ROADMAP.md) for what that takes.

## FAQ

See [docs/FAQ.md](docs/FAQ.md). Short version: Murmur is free and open source, speech runs on your PC in local mode, there is no telemetry, and updates come from GitHub Releases.

## Troubleshooting

See [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md). It covers SmartScreen, microphone setup, empty transcripts, paste blocks, provider setup, startup failures, uninstall, and portable mode.

Default shortcuts are in [docs/KEYBOARD-SHORTCUTS.md](docs/KEYBOARD-SHORTCUTS.md). Change them on the Shortcuts page.

Measured speech results are in [docs/BENCHMARKS.md](docs/BENCHMARKS.md). The plan for what comes next is in [docs/ROADMAP.md](docs/ROADMAP.md).

## Layout

- `crates/dictate-cli` - engine, CLI, local HTTP API and the embedded web UI (`web/`).
- `crates/dictate-app` - Tauri shell, tray, island, companion, overlay and permissions.
- `crates/dictate-core` - settings, secrets and shared platform helpers.
- `engines/cascade` - Python speech sidecar (sherpa-onnx, faster-whisper, Silero VAD) and its packaging.
- `catalog/models.json` - model catalogue data.
- `docs/images` - screenshots and artwork for this README.

## Credits

- The clipboard paste receipt design is adapted from [Handy](https://github.com/cjpais/Handy) (MIT). See [NOTICE](NOTICE).
- Speech recognition builds on [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [faster-whisper](https://github.com/SYSTRAN/faster-whisper) and [Silero VAD](https://github.com/snakers4/silero-vad).
- The desktop shell is built with [Tauri](https://tauri.app).

## Contribute

- [CONTRIBUTING.md](CONTRIBUTING.md) - how to set up, run checks, and open a pull request.
- [CHANGELOG.md](CHANGELOG.md) - what changed in each version.
- [SECURITY.md](SECURITY.md) - how to report a security issue privately.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) - the community standard.

## License

AGPL-3.0-only. See [LICENSE](LICENSE) and [NOTICE](NOTICE); source files carry SPDX headers.

<p align="center"><sub>If Murmur is useful to you, a star helps other Windows users find it.</sub></p>
