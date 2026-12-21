<p align="center">
  <img src="docs/images/banner.png" alt="Murmur: your computer, on voice." width="100%">
</p>

# Murmur

Murmur is a local-first voice dictation app and desktop assistant for Windows 10 and 11 (x64). It turns speech into clean text in any app, writes at the cursor, and can answer questions about the screen and act in desktop apps with the user's confirmation.

[![Latest release](https://img.shields.io/github/v/release/PedroNascimento09/murmur?style=flat-square&label=release)](https://github.com/PedroNascimento09/murmur/releases/latest)
[![License](https://img.shields.io/badge/license-AGPL--3.0--only-blue?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-lightgrey?style=flat-square)](#requirements)

## Overview

- **Dictation:** press `Ctrl+Alt+D`, speak, and insert clean text into the focused app. Cleanup rules, personal vocabulary, snippets, tone, and optional model rewriting are configurable. Text can be pasted with clipboard restore, typed, or copied to the clipboard. `Ctrl+Alt+Z` undoes the last insertion.
- **AI Writer:** press `Ctrl+Alt+M` and ask for text at the cursor, or let Murmur plan and run desktop tasks. A review switch keeps drafts in the card until you confirm them.
- **Screen-aware assistance:** control and location questions use the accessibility tree; text questions use Windows OCR; image and video questions can use a local vision model or a vision-capable provider. Murmur can draw temporary annotations and click, type, scroll, drag, switch windows, work with files, and run PowerShell commands with confirmation before risky steps.
- **Models and providers:** speech recognition runs locally with Parakeet, Whisper, Moonshine, or SenseVoice paths. Text generation can use local GGUF models, Ollama, LM Studio, LocalAI, cloud APIs, or CLI agents.
- **Privacy:** in local mode, audio, transcripts, and screen pixels stay on the computer. There is no telemetry. The update check to GitHub Releases is the only automatic external request.

## Screenshots

| Home | Dictation | AI Writer |
| --- | --- | --- |
| ![Home](docs/images/screenshot-home.png) | ![Dictation](docs/images/screenshot-dictation.png) | ![AI Writer](docs/images/screenshot-ai-writer.png) |
| **Murmur** | **Cleanup** | **History** |
| ![Murmur](docs/images/screenshot-murmur.png) | ![Cleanup](docs/images/screenshot-cleanup.png) | ![History](docs/images/screenshot-history.png) |

## Requirements

- Windows 10 or 11, x64.
- WebView2 Runtime. It is included in Windows 11 and most Windows 10 installations.
- The installer is per-user and needs no administrator rights.
- Build from source also needs Rust stable 1.85 or newer, Node 24, and Python 3.11 or newer for the speech sidecar.

## Installation

1. Download `Murmur-Windows-Setup.exe` from [Releases](https://github.com/PedroNascimento09/murmur/releases/latest).
2. Run the installer.
3. On first launch, the welcome flow helps choose a microphone, a voice model, and a model provider. Each step can be skipped and completed later in the app.

Release installers are code-signed when the signing secrets are configured. If a release is not signed, Windows SmartScreen can show a warning. Every release includes `SHA256SUMS.txt`; see [Verifying a release](#verifying-a-release).

## Getting started

| Action | Default shortcut |
| --- | --- |
| Dictate (hold or tap) | `Ctrl+Alt+D` |
| Dictate hands-free | `Ctrl+Alt+Shift+D` |
| Open Murmur | `Ctrl+Alt+M` |
| Undo last insertion | `Ctrl+Alt+Z` |
| Open command palette | `Ctrl+K` |
| Stop a Murmur task | `Esc` |

All shortcuts can be changed on the **Shortcuts** page. The **Dictation** page selects the speech model, language fallback, and insert method. The **AI Writer** page selects the model provider and action settings. The **Settings** page shows the current engine, model, provider, and update state.

## Models and language support

Speech models are installed from the **Dictation** page or with `engines/cascade/scripts/setup_models.py`. Supported paths include Parakeet TDT 0.6B v2 and v3, Whisper models through faster-whisper and torch, whisper.cpp, WhisperX alignment, Moonshine, and SenseVoice.

The [model catalog](catalog/models.json) and [manifests](catalog/manifests) record each model's source, license, files, and evidence level. Only models with a validated manifest are marked `verified`; other entries are marked `documented`.

Language support depends on the installed speech model. Parakeet TDT 0.6B v3 declares `pt-PT`, `en`, `es`, `fr`, `de`, and `it`; only `pt-PT` is validated in this build. Whisper models detect the language from the audio. Cleanup and language detection cover the 26 languages listed in `docs/COMMANDS.md`, limited to the languages the installed model supports.

## Build from source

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

## Checks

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

## Privacy and network access

- In local mode, speech recognition runs on the computer. Audio is not sent to a provider.
- Screen questions capture the screen for the request. **Keep a short screen memory** in AI Writer settings is off by default; when enabled, the last four frames of the front window stay in memory only and are never written to disk.
- Cloud providers are used only after the user configures a provider and selects it. API keys are stored through Windows protection, not in the plain settings file.
- The app loads no CDN resources and makes no analytics requests. The update check to GitHub Releases is the only automatic external call.
- The app checks for a newer release at start and from **Settings → Check for updates**. It installs only after the user presses **Update now** and then **Restart Murmur**.

## Releases and updates

Tagging `v<version>` starts `.github/workflows/release.yml`. The tag must match the workspace version in `Cargo.toml`. The workflow runs the CI checks, builds the speech engine, binaries, and installer, and publishes:

| Asset | Purpose |
| --- | --- |
| `Murmur-Windows-Setup.exe` | Windows installer for a new installation. |
| `dictate-windows.zip` | In-app update archive with `dictate.exe`, `dictate-app.exe`, `dictate-engine`, and `WebView2Loader.dll`. |
| `SHA256SUMS.txt` | SHA-256 checksums for both downloads. |
| `SHA256SUMS.txt.sig`, `SHA256SUMS.txt.pem` | Sigstore signature and certificate for the checksum file. |

### Verifying a release

```sh
sha256sum -c SHA256SUMS.txt
cosign verify-blob --signature SHA256SUMS.txt.sig --certificate SHA256SUMS.txt.pem \
  --certificate-identity-regexp 'https://github.com/PedroNascimento09/murmur/.*' \
  --certificate-oidc-issuer https://github.com SHA256SUMS.txt
gh attestation verify Murmur-Windows-Setup.exe --repo PedroNascimento09/murmur
```

The app verifies the downloaded update archive against `SHA256SUMS.txt` before installation. See [SECURITY.md](SECURITY.md) for the security policy and reporting instructions.

## Documentation

- [Commands and setup](docs/COMMANDS.md): voice commands, tools, providers, settings, and examples.
- [Keyboard shortcuts](docs/KEYBOARD-SHORTCUTS.md).
- [FAQ](docs/FAQ.md).
- [Troubleshooting](docs/TROUBLESHOOTING.md): SmartScreen, microphone, paste blocks, provider setup, uninstall, and portable mode.
- [Benchmarks](docs/BENCHMARKS.md): measured results on the test machine.
- [Roadmap](docs/ROADMAP.md) and [documentation index](docs/index.md).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md) before opening a pull request. Bug reports and feature requests use the GitHub issue templates. Report security issues privately as described in [SECURITY.md](SECURITY.md).

## License and credits

Murmur is licensed under AGPL-3.0-only. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Source files carry SPDX headers.

- Clipboard paste receipt design adapted from [Handy](https://github.com/cjpais/Handy) (MIT).
- Speech recognition uses [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [faster-whisper](https://github.com/SYSTRAN/faster-whisper), and [Silero VAD](https://github.com/snakers4/silero-vad).
- The desktop shell is built with [Tauri](https://tauri.app).
