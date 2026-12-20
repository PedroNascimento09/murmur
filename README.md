# Murmur

Murmur is a local-first voice and automation suite for Windows 10 and 11 (x64). It brings together two complementary modes in one app:

- **Dictate & AI Writer**: fast push-to-talk and hands-free dictation into any app, smart cleanup of the result, and an AI Writer that writes, rewrites, translates or replies directly at the cursor of the active app.
- **Murmur Desktop Co-Pilot**: a continuous voice agent that can inspect the screen, use the accessibility tree, run batches of actions, answer with on-screen notes and annotations, remember where a task stopped, and stop immediately when you touch the mouse or keyboard.

The command line tool is `dictate`; `dictate app` opens the desktop app. Speech recognition runs on this computer. In local mode, audio never leaves it, and there is no telemetry.

For every voice command, desktop tool, instant reflex and model provider setup example, see [docs/COMMANDS.md](docs/COMMANDS.md).

## Status

- Platform: Windows 10 and 11, x64. The global hotkeys, the island, the companion dot, screen annotations and desktop actions are Windows-only for now.
- Version: 0.1.0. No public installer or signed release has been published yet, and there is no code-signing certificate. Tagging a version as `v<version>` runs `.github/workflows/release.yml`, which builds and publishes `Murmur-Windows-Setup.exe` (global Windows setup), `dictate-windows.zip` (in-app update archive) and `SHA256SUMS.txt`. An installed app checks GitHub Releases when it starts and from **Settings → Check for updates**; it shows the new version with its release notes and installs only after you press **Update now** and then **Restart Murmur**.
- Speech model downloads need either the bundled engine (`dictate-engine.exe`, which supports `--download-models --only <model>`) or Python with the sidecar setup script. A source checkout without either can still dictate with an already installed model, but cannot download speech models from the app.
- AI Writer and Murmur model downloads are managed by the app (pinned URLs, SHA-256 verification) and do not need Python.

## Dictate & AI Writer

**Dictation** lives on the Dictation page and in the island. Hold or tap the dictation shortcut (`Ctrl+Alt+D` by default), speak, and the text lands in the focused window. It supports:

- Push-to-talk and hands-free recording.
- Three delivery modes: paste (restores the clipboard afterwards), typing, and clipboard-only (`Ctrl+V`).
- Undo of the last insertion, history, notes, and live captions.
- **Cleanup** on the Cleanup page: filler removal, grammar and punctuation correction, tone (formal, casual, excited), a personal vocabulary, snippets and optional model-backed rewriting. Local deterministic rules run first; a configured local or cloud model is used only when enabled.

**AI Writer** writes at the cursor. Start Murmur listening in any app (`Ctrl+Alt+M` by default) and ask for text, for example "write a short poem about the sea", "rewrite this in a formal tone", "translate this to English" or "reply to this email". When the request is purely textual:

- The current selection and window context are read for the request.
- The configured BYOM provider generates the result.
- The result is inserted into the focused field of the original window using the dictation delivery mode, without opening menus or moving the mouse.
- If the focus changed or **Show me the draft before it lands** (`writer_review`) is on, the draft stays in the companion card and is inserted only after you press **Confirm**.
- If the request needs clicks, typing into another app, files or commands, it is handled as a Murmur co-pilot task instead, not as a plain text draft.

The AI Writer page also has an **Engine & connection** section for BYOM setup, a **Try it** box for testing with text, and **Insert at cursor** for a manual landing. AI Writer and Murmur are separate from dictation: the dictation shortcut never triggers agent actions.

## Murmur Desktop Co-Pilot

Murmur is the desktop co-pilot. Press the Murmur shortcut (`Ctrl+Alt+M`), or show the companion dot, and speak continuously. Murmur:

- Keeps listening and sends a request when you pause. The companion dot shows **Listening**, **Generating**, **Acting** and **Needs a look**.
- Runs a local reflex layer for quick voice rules (pause, resume, stop, key answers, short reflexive captions) without waiting for a model.
- Uses a Windows accessibility tree for controls, windows and web content, with numbered controls (`#1`, `#2`, ...) and action batches for clicking, typing, pressing keys, scrolling, dragging and focusing windows.
- Uses on-demand vision and OCR when a request needs it (`read_screen`, `inspect_screen`); text-only models get OCR lines with control positions.
- Shows on-screen annotations: circles, pointer highlights and floating **click-through** notes (`screen_note`). Annotations are shown in a separate overlay window and never take focus.
- Saves task memory and can resume where a task stopped; **Continue** picks the task back up.
- Interrupts a running task when the window changes or the user pauses, presses Esc, closes the dot or stops input. Destructive or unnamed actions (`write_file`, `run_command`, closing unnamed windows, destructive clicks) wait for confirmation in the companion card or island.
- Returns control to the user when a task finishes, errors, is declined or is stopped; a stopped or declined task does not leave the coordinator busy, so the next dictation or request can start.

## BYOM Architecture

Bring your own model. Every reasoning request goes through one provider contract (`AgentProvider`), whether the model is a local GGUF file, a local OpenAI-compatible server, a cloud API or an external CLI agent.

| Provider group | How it is used |
| --- | --- |
| Built-in local GGUF | 12 downloadable models (Qwen3, Gemma, Llama, Mistral and Phi families) run with a managed `llama-server` on loopback. Selected on the AI Writer page or downloaded during first-run setup. |
| Local OpenAI-compatible servers | Ollama (`http://127.0.0.1:11434/v1`), LM Studio (`http://127.0.0.1:1234/v1`), LocalAI (`http://127.0.0.1:8080/v1`) and a custom server address. Murmur discovers running local servers and their models. |
| Cloud APIs | OpenAI, OpenRouter, Groq, Together AI, DeepSeek, Mistral, xAI, Moonshot Kimi, Cerebras, Fireworks AI, Anthropic and Google Gemini. A provider key is needed for the selected provider. |
| External CLI agents | `claude`, `codex`, `opencode`, `kilocode` and `gemini`, when installed on this computer. |

Speech recognition is also bring-your-own: the Python sidecar (`engines/cascade`, using sherpa-onnx, faster-whisper and related runtimes) or the bundled engine serves voice models such as Parakeet, Whisper, Moonshine and SenseVoice. Cleanup can use deterministic local rules, a discovered local model, or an API key you configure on the Cleanup page.

## Architecture Diagram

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

## Installation & Build from Source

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

`dictate app` starts the engine on loopback and opens the Murmur window. On first run the welcome flow asks for a microphone, a voice model and how AI Writer and Murmur should think (built-in local model, Ollama/LM Studio/LocalAI, an API key or a CLI agent). You can skip setup; the Home page then shows a setup card and **Settings → Health check** shows what is missing.

For dictation from source, install a voice model from the Dictation page or from a terminal:

```sh
engines/cascade/.venv/Scripts/python.exe engines/cascade/scripts/setup_models.py --stt parakeet
```

Build a release binary with `cargo build --release` (or `cargo tauri build` from `crates/dictate-app` if Tauri CLI is installed).

### Releases and updates

`.github/workflows/release.yml` runs on a `v*` tag and fails if the tag does not match the workspace version in `Cargo.toml`. A release contains three required assets:

| Asset | Purpose |
| --- | --- |
| `Murmur-Windows-Setup.exe` | Mandatory global Windows setup for a new install. Architecture-specific installers may be added later, but the global setup must exist or the release job fails. |
| `dictate-windows.zip` | In-app update archive with `dictate.exe`, `dictate-app.exe`, the `dictate-engine` folder and `WebView2Loader.dll` when the build produces it. |
| `SHA256SUMS.txt` | SHA-256 checksums for the setup and the update archive. |

Opening Murmur (or reloading the app window) checks GitHub Releases; the app shows a newer release with its notes and waits for **Update now**. It verifies the downloaded zip against `SHA256SUMS.txt`, stages it, and after **Restart Murmur** replaces the installed files and starts the app again. The NSIS installer uses the per-user install mode so the update can write to its own folder without administrator rights. Installers are unsigned for now, so Windows SmartScreen can show a warning.

### Checks

```sh
cd crates/dictate-cli/web && npm run build && npm test
cd ../../..
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The same checks run in `.github/workflows/ci.yml`. Python sidecar tests live in `engines/cascade/tests` and need `pytest` installed in the sidecar environment.

## Security & Privacy

- **Local by default.** Speech recognition runs on this computer in the Python sidecar or bundled engine. With a local model or local server, audio, transcripts and prompts stay on the PC.
- **No telemetry or hidden network calls.** No analytics, crash reporting, remote fonts or CDNs. The automatic network call is the update check to GitHub Releases when the app starts. Model and runtime downloads happen only when you start them; they use pinned versions and SHA-256 checksums, and a mismatching file is removed.
- **Cloud and CLI are opt-in.** A request goes to a cloud provider only when you configure that provider and use it. Screen context, selections and clipboard text are included only in the request sent to the provider you chose.
- **Keys are protected.** Provider keys are stored through Windows protection for your account (Murmur keys in Windows Credential Manager, provider keys encrypted for your Windows account); they never live in the settings file and are sent only to the chosen provider. The Hugging Face token is used only for gated model downloads.
- **Local data stays local.** Settings, history, notes, reminders, task memory and models live in `%APPDATA%\murmur` (or beside the executable in a portable layout). History and notes can be deleted from the app.
- **Action safety.** Murmur asks before destructive or unnamed actions, stops when the user interrupts, and its overlay is click-through and never takes keyboard focus. Do not run untrusted models or CLI agents with access to secrets you do not want them to use.
- **Repository hygiene.** `.gitignore` excludes build output, virtual environments, downloaded `.gguf`/model files, recordings (`*.wav`, except committed test fixtures), local app data such as `task.json`, logs, temporary files and key material (`.env`, `*.key`, `*.pem`).

## Layout

- `crates/dictate-cli` - engine, CLI, local HTTP API and the embedded web UI (`web/`).
- `crates/dictate-app` - Tauri shell, tray, island, companion, overlay and permissions.
- `crates/dictate-core` - settings, secrets and shared platform helpers.
- `engines/cascade` - Python speech sidecar (sherpa-onnx, faster-whisper) and its packaging.
- `catalog/models.json` - model catalogue data.

## License

AGPL-3.0-only. See `LICENSE` and `NOTICE`; source files carry SPDX headers.
