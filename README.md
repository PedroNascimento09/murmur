<p align="center">
  <img src="docs/images/banner.png" alt="Murmur: Your computer, on voice." width="100%">
</p>

<p align="center">
  <a href="https://github.com/PedroNascimento09/murmur/releases/latest"><img src="https://img.shields.io/github/v/release/PedroNascimento09/murmur?style=flat-square&label=release&color=ff6b55" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-2ea3a3?style=flat-square" alt="Platform">
  <img src="https://img.shields.io/badge/license-AGPL--3.0-1f2328?style=flat-square" alt="License">
  <a href="https://github.com/PedroNascimento09/murmur/stargazers"><img src="https://img.shields.io/github/stars/PedroNascimento09/murmur?style=flat-square&color=f5c542" alt="Stars"></a>
</p>

<p align="center"><strong>The open-source Skydive alternative for Windows.</strong> Dictation in any app, AI Writer at your cursor, co-pilot that acts with you.</p>

<p align="center"><a href="https://github.com/PedroNascimento09/murmur/releases/latest"><strong>Download for Windows</strong></a></p>

<img src="docs/images/install-steps.png" alt="Install: download, run, dictate.">

## Do it

Hold `Ctrl+Alt+D`, speak. Clean text lands where your cursor is. Clipboard comes back ~0.2 s later.

<img src="docs/images/clipboard-restore.png" alt="Paste restores your clipboard.">

![Home](docs/images/screenshot-home.png)

## Local by default

<img src="docs/images/local-by-default.png" alt="Voice to PC to app. Cloud crossed out.">

No telemetry. Keys in Windows protection. Cloud only when you choose it.

## Bring your own model

<img src="docs/images/byom-providers.png" alt="Local GGUF, Ollama, LM Studio, cloud APIs, CLI agents.">

## Screens

| Dictate side | Co-pilot side |
| --- | --- |
| ![Dictation](docs/images/screenshot-dictation.png) | ![Murmur](docs/images/screenshot-murmur.png) |
| ![AI Writer](docs/images/screenshot-ai-writer.png) | ![Cleanup](docs/images/screenshot-cleanup.png) |
| ![History](docs/images/screenshot-history.png) | ![Island](docs/images/island-options.png) |

<p align="center">
  <img src="docs/images/island-options.png" height="72" alt="Island options">
  &nbsp;
  <img src="docs/images/island-listening.png" height="72" alt="Island listening">
</p>

## Vs Skydive

| | Murmur | ChatGPT Skydive |
| --- | --- | --- |
| Platform | Windows 10/11 | macOS only |
| Cost | Free, AGPL-3.0 | ChatGPT Pro/Business plan |
| Speech | On your PC | Cloud |
| Screen | Local or your provider, with confirmations | Live video to ChatGPT |
| Dictation in any app | Yes | Not its focus |
| Models | BYOM | ChatGPT models |
| Source | Public | Closed |

*Skydive facts: OpenAI public help pages, December 2026.*

## Details

<details>
<summary><strong>Dictation and AI Writer</strong></summary>

Push-to-talk and hands-free. Paste, type, or clipboard delivery. Undo, history, notes, live captions. Cleanup: fillers, grammar, tone, vocabulary, snippets, optional model rewrite.

AI Writer (`Ctrl+Alt+M`): write, rewrite, translate, reply at the cursor. Draft review before it lands. Clicks and files go to the co-pilot.

</details>

<details>
<summary><strong>Murmur co-pilot</strong></summary>

Continuous voice. Local reflex rules without a model. Accessibility tree with numbered controls. OCR and vision on demand. On-screen notes that never take focus. Task memory with Continue. Stops on Esc, window change, or your input. Destructive actions wait for your OK.

</details>

<details>
<summary><strong>Architecture</strong></summary>

```text
Tauri app (tray, island, dot, overlay)
  └─ loopback HTTP + token
Rust CLI/server (dictate, insert, write, reflex, agent)
  ├─ Speech: Python sidecar / bundled engine (Parakeet, Whisper)
  ├─ LLM: llama-server / Ollama / LM Studio / cloud / CLI
  └─ Data: %APPDATA%\murmur
```

</details>

<details>
<summary><strong>Build from source</strong></summary>

Needs Windows 10/11 x64, Rust stable, Node 24, Python 3.11+.

```sh
cd crates/dictate-cli/web && npm ci && npm run build
cd ../../..
cargo build
target/debug/dictate.exe app
```

Checks:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

</details>

<details>
<summary><strong>Releases and updates</strong></summary>

Tag `v<version>` builds `Murmur-Windows-Setup.exe`, `dictate-windows.zip`, and `SHA256SUMS.txt`. The app checks GitHub Releases on start. It installs only after you press **Update now**.

Installer is unsigned. SmartScreen can warn. Choose **More info → Run anyway**.

</details>

## Links

- [Commands](docs/COMMANDS.md) · [FAQ](docs/FAQ.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Shortcuts](docs/KEYBOARD-SHORTCUTS.md)
- [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [Code of Conduct](CODE_OF_CONDUCT.md)
- [License](LICENSE) AGPL-3.0-only · [Notice](NOTICE)

Credits: paste receipts adapted from [Handy](https://github.com/cjpais/Handy) (MIT). Speech: [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [faster-whisper](https://github.com/SYSTRAN/faster-whisper), [Silero VAD](https://github.com/snakers4/silero-vad). Shell: [Tauri](https://tauri.app).

<p align="center"><sub>If Murmur helps you, a star helps others find it.</sub></p>
