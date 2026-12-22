<p align="center">
  <img src="docs/images/banner.png" alt="Murmur: your computer, on voice." width="100%">
</p>

<h1 align="center">Murmur</h1>

<p align="center">
  <strong>Local-first voice dictation and a desktop assistant for Windows.</strong><br>
  Speak instead of typing. Clean text lands in any app, or Murmur can look at the screen and act in your apps with your confirmation.
</p>

<p align="center">
  <a href="https://github.com/PedroNascimento09/murmur/releases/latest"><img src="https://img.shields.io/github/v/release/PedroNascimento09/murmur?style=for-the-badge&label=release&color=ff6b55" alt="Latest release"></a>
  <a href="https://github.com/PedroNascimento09/murmur/stargazers"><img src="https://img.shields.io/github/stars/PedroNascimento09/murmur?style=for-the-badge&color=f5c542" alt="Stars"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-2ea3a3?style=for-the-badge" alt="Windows 10 and 11 x64">
  <img src="https://img.shields.io/badge/license-AGPL--3.0--only-555555?style=for-the-badge" alt="License: AGPL-3.0-only">
  <img src="https://img.shields.io/badge/local--first-no%20telemetry-f5c542?style=for-the-badge" alt="Local-first, no telemetry">
</p>

<p align="center">If Murmur helps you, a star helps other people find it.</p>

<p align="center">
  <a href="#install"><strong>Download</strong></a> &nbsp;·&nbsp;
  <a href="#screenshots"><strong>Screenshots</strong></a> &nbsp;·&nbsp;
  <a href="#features"><strong>Features</strong></a> &nbsp;·&nbsp;
  <a href="#build-from-source"><strong>Build from source</strong></a> &nbsp;·&nbsp;
  <a href="docs/COMMANDS.md"><strong>Documentation</strong></a>
</p>

Murmur turns speech into clean text in any Windows app, writes at the cursor, and can answer questions about the screen or run desktop tasks. In local mode, speech recognition runs on your PC. You choose the model: a local GGUF file, a local server, a cloud API, or a CLI agent.

## Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <a href="docs/images/screenshot-home.png"><img src="docs/images/screenshot-home.png" alt="Home" width="100%"></a><br>
      <sub><b>Home</b></sub>
    </td>
    <td align="center" width="50%">
      <a href="docs/images/screenshot-dictation.png"><img src="docs/images/screenshot-dictation.png" alt="Dictation" width="100%"></a><br>
      <sub><b>Dictation</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="docs/images/screenshot-ai-writer.png"><img src="docs/images/screenshot-ai-writer.png" alt="AI Writer" width="100%"></a><br>
      <sub><b>AI Writer</b></sub>
    </td>
    <td align="center" width="50%">
      <a href="docs/images/screenshot-murmur.png"><img src="docs/images/screenshot-murmur.png" alt="Murmur" width="100%"></a><br>
      <sub><b>Murmur</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="docs/images/screenshot-cleanup.png"><img src="docs/images/screenshot-cleanup.png" alt="Cleanup" width="100%"></a><br>
      <sub><b>Cleanup</b></sub>
    </td>
    <td align="center" width="50%">
      <a href="docs/images/screenshot-history.png"><img src="docs/images/screenshot-history.png" alt="History" width="100%"></a><br>
      <sub><b>History</b></sub>
    </td>
  </tr>
</table>

## Features

### Dictation

- Press and hold or tap `Ctrl+Alt+D`, speak, and release. Clean text lands in the focused app.
- Cleanup can remove fillers, fix punctuation and casing, apply tone, use your vocabulary and snippets, and optionally rewrite with a model.
- Choose how text arrives: paste with clipboard restore, typed input, or clipboard only. `Ctrl+Alt+Z` undoes the last insertion.
- Use hands-free dictation with `Ctrl+Alt+Shift+D`.
- The island shows the microphone level and live text without taking focus from your app.

### AI Writer and desktop actions

- Press `Ctrl+Alt+M` and ask AI Writer to write or rewrite text at the cursor. Turn on **Show me the draft before it lands** to review first.
- Let Murmur plan and run desktop tasks: it can click, type, scroll, drag, switch windows, work with files, and run PowerShell commands. Risky steps ask for confirmation before they run.
- Take control at any time. Moving the mouse pauses a running task, and `Esc` stops it.

### Screen awareness

- **Silent router:** location and control questions use the accessibility tree, text questions use Windows OCR, and image or video questions use a local vision model or a vision-capable provider.
- **Screen memory:** **Keep a short screen memory** in AI Writer settings is on by default. The last 30 frames of the front window stay in memory only, so screen questions can look back with `seconds_ago`. Turn it off to capture the screen only when you ask a screen question. Nothing is written to disk.
- **Annotations:** circles, labels, arrows, and click-through notes can point at controls on screen. They clear when you click, switch away, or ask Murmur to clear them.

## Models and providers

| Group | What Murmur supports |
| --- | --- |
| Local GGUF | Qwen3, Gemma, Llama, Mistral, and Phi writer models on a managed `llama-server` on port `8177`. Installed models show their RAM need. |
| Screen vision | Optional local vision profiles: SmolVLM2 2.2B on 8–16 GB RAM, Qwen2.5-VL 3B on 16 GB or more, and Moondream 2. Under 8 GB, Murmur uses the accessibility tree and OCR only. |
| Local servers | Ollama, LM Studio, and LocalAI are detected automatically, and installed models appear as one-click choices. |
| Cloud APIs | OpenAI, Anthropic, Google Gemini, OpenRouter, Groq, Together AI, DeepSeek, Mistral, xAI Grok, Moonshot Kimi, Cerebras, and Fireworks AI. |
| CLI agents | `claude`, `codex`, `opencode`, `kilocode`, and `gemini`. Murmur marks tools found on your `PATH` as **Detected on your PC**. |

Speech recognition runs on your PC with Parakeet TDT 0.6B v2 and v3, Whisper models through faster-whisper and torch, whisper.cpp, WhisperX alignment, Moonshine, and SenseVoice.

The [model catalog](catalog/models.json) and [manifests](catalog/manifests) record each model's source, license, files, and evidence level. Only models with a validated manifest are marked `verified`; other entries are marked `documented`.

Language support depends on the installed speech model. Parakeet TDT 0.6B v3 declares `pt-PT`, `en`, `es`, `fr`, `de`, and `it`; only `pt-PT` is validated in this build. Whisper models detect the language from the audio. Cleanup and language detection cover the 26 languages listed in [docs/COMMANDS.md](docs/COMMANDS.md), limited to the languages the installed model supports.

## Install

**Requirements:** Windows 10 or 11 (x64) and the WebView2 Runtime. WebView2 is included in Windows 11 and most Windows 10 installations.

1. Download **[Murmur-Windows-Setup.exe](https://github.com/PedroNascimento09/murmur/releases/latest)** from Releases.
2. Run the installer. It installs for the current user and needs no administrator rights.
3. On first launch, the welcome flow helps choose a microphone, a voice model, and a model provider. Each step can be skipped and finished later.

> [!NOTE]
> Release installers are code-signed when the signing secrets are configured. If a release is not signed, SmartScreen can show a warning. Every release includes `SHA256SUMS.txt`.

## Shortcuts

| Action | Default shortcut |
| --- | --- |
| Dictate (hold or tap) | `Ctrl+Alt+D` |
| Dictate hands-free | `Ctrl+Alt+Shift+D` |
| Open Murmur | `Ctrl+Alt+M` |
| Undo last insertion | `Ctrl+Alt+Z` |
| Open command palette | `Ctrl+K` |
| Stop a Murmur task | `Esc` |

Change them on the **Shortcuts** page. The **Dictation** page selects the speech model, language fallback, and insert method. The **AI Writer** page selects the model provider and action settings. The **Settings** page shows the current engine, model, provider, and update state.

## Build from source

Requirements: Rust stable 1.85 or newer, Node 24 for the web bundle, and Python 3.11 or newer for the speech sidecar.

```sh
git clone https://github.com/PedroNascimento09/murmur.git
cd murmur

cd crates/dictate-cli/web
npm ci
npm run build
cd ../../..

cargo build --release
target/release/dictate.exe app
```

To run the Python speech sidecar from a source checkout:

```sh
cd engines/cascade
python -m venv .venv
.venv/Scripts/python.exe -m pip install -r requirements.txt
.venv/Scripts/python.exe scripts/setup_models.py --stt parakeet
```

### Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

cd crates/dictate-cli/web
npm run build
npm test
cd ../../..

python scripts/validate_catalog.py
```

Python sidecar checks run in `engines/cascade` with `pytest`, `ruff check dictate_cascade scripts tests`, and `mypy dictate_cascade --ignore-missing-imports`. The same checks run in CI on every push and pull request.

## Architecture

| Component | Responsibility |
| --- | --- |
| `crates/dictate-app` | Tauri desktop shell: tray, window, island, companion dot, overlays, and capabilities. |
| `crates/dictate-cli` | Engine, CLI, loopback HTTP API, screen capture and routing, input delivery, AI Writer, and the embedded web UI in `web/`. |
| `crates/dictate-core` | Settings, secrets storage through Windows protection, shortcuts, and platform helpers. |
| `engines/cascade` | Python speech sidecar: sherpa-onnx, faster-whisper, VAD, model setup, and the bundled engine build. |
| `catalog` | Model catalog, per-model manifests, and pinned SHA-256 hashes. |
| `scripts` | Catalog validation and release packaging. |

Local data is stored in `%APPDATA%\murmur`. Place a file named `dictate.portable` beside the executable to keep data in `dictate-data` beside it instead.

## Privacy

| Guarantee | How it works |
| --- | --- |
| Speech stays local | In local mode, speech recognition runs on the computer and audio is not sent to a provider. |
| Screen capture is in memory only | **Keep a short screen memory** is on by default and keeps the last 30 frames of the front window in memory only. Turn it off in AI Writer settings to capture the screen only when you ask a screen question. |
| Keys are protected | Cloud provider API keys and tokens are stored through Windows protection, not in the plain settings file. |
| No telemetry | The app has no analytics. It loads no CDN resources. The update check to GitHub Releases is the only automatic external call. |
| Updates need a click | Murmur checks for a newer release at start and from **Settings → Check for updates**. It installs only after you press **Update now** and then **Restart Murmur**. |

## Releases and verification

Tagging `v<version>` starts `.github/workflows/release.yml`. The tag must match the workspace version in `Cargo.toml`. The workflow runs the CI checks, builds the speech engine, binaries, and installer, and publishes:

| Asset | Purpose |
| --- | --- |
| `Murmur-Windows-Setup.exe` | Windows installer for a new installation. |
| `dictate-windows.zip` | In-app update archive with `dictate.exe`, `dictate-app.exe`, `dictate-engine`, and `WebView2Loader.dll`. |
| `SHA256SUMS.txt` | SHA-256 checksums for both downloads. |
| `SHA256SUMS.txt.sig`, `SHA256SUMS.txt.pem` | Sigstore signature and certificate for the checksum file. |

<details>
<summary><strong>Verify a release</strong></summary>

```sh
sha256sum -c SHA256SUMS.txt
cosign verify-blob --signature SHA256SUMS.txt.sig --certificate SHA256SUMS.txt.pem \
  --certificate-identity-regexp 'https://github.com/PedroNascimento09/murmur/.*' \
  --certificate-oidc-issuer https://github.com SHA256SUMS.txt
gh attestation verify Murmur-Windows-Setup.exe --repo PedroNascimento09/murmur
```

The app verifies the downloaded update archive against `SHA256SUMS.txt` before installation. See [SECURITY.md](SECURITY.md) for the security policy and reporting instructions.

</details>

## Documentation

| Guide | What it covers |
| --- | --- |
| [Commands and setup](docs/COMMANDS.md) | Voice commands, tools, providers, settings, and examples. |
| [Keyboard shortcuts](docs/KEYBOARD-SHORTCUTS.md) | Default shortcuts and how to change them. |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | SmartScreen, microphone, paste blocks, provider setup, uninstall, and portable mode. |
| [Benchmarks](docs/BENCHMARKS.md) | Measured results on the test machine. |
| [Privacy](docs/PRIVACY.md) | What stays on this computer, where, and what can leave it. |
| [FAQ](docs/FAQ.md) | Common questions about privacy, models, and support. |
| [Roadmap](docs/ROADMAP.md) | Completed work and open items. |

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md) before opening a pull request. Bug reports and feature requests use the GitHub issue templates. Report security issues privately as described in [SECURITY.md](SECURITY.md).

## License and credits

Murmur is licensed under AGPL-3.0-only. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Source files carry SPDX headers.

- Clipboard paste receipt design adapted from [Handy](https://github.com/cjpais/Handy) (MIT).
- Speech recognition uses [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [faster-whisper](https://github.com/SYSTRAN/faster-whisper), and [Silero VAD](https://github.com/snakers4/silero-vad).
- The desktop shell is built with [Tauri](https://tauri.app).

<p align="center"><sub>Murmur · Local-first dictation and desktop assistance for Windows 10 and 11 (x64) · AGPL-3.0-only</sub></p>
