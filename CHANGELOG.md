# Changelog

All notable changes to Murmur are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [0.1.1] - 2026-12-21

### Added

- Screen eyes: DXGI dirty-rect capture, a 4-shot ring buffer, a 4-second accessibility-tree cache, Windows OCR and the silent router behind `inspect_screen(question, region?, seconds_ago?)`.
- Local screen vision model on a separate `llama-server` on port 8178, loaded on demand and unloaded after 2 idle minutes, with RAM-based profiles (Qwen2.5-VL 3B, SmolVLM2 2.2B, Moondream 2) and a one-click install card on the AI Writer page.
- Proactive on-screen tips with a **Show tips** switch and the `GET /eyes/events` stream.
- Pointer glide uses injected input with cubic ease-out (190 ms Normal, 80 ms Fast), a **Cursor speed** option, and stops at once when you move the mouse. Human mouse movement now pauses a running task.
- Local GGUF models show clear labels and RAM needs (for example **Fast · 4 GB RAM**, **Balanced · 8 GB RAM**, **Vision + High precision · 16 GB RAM**).
- Ollama servers that do not answer `/v1/models` are read through `/api/tags`; picking Ollama, LM Studio or LocalAI runs discovery automatically.
- CLI tools found on the PATH show a **Detected on your PC** indicator in the setup flow and picker.
- App-aware tone rules: Outlook, Word and Thunderbird default to formal; Discord, WhatsApp and Telegram to casual; VS Code, Cursor and Terminal to technical. Override each app in the Tone dialog or `app_styles` in settings.
- Inline dictation commands that run while dictation finishes.
- Live cursor streaming for AI Writer turns that land in the focused window.
- WinRT speech replies for short Murmur answers, with `GET /voice/state` and `POST /voice/stop`.
- Companion speech partials, 400 ms VAD auto-calibration and sustained barge-in during speech.
- Early intent detection for short task starts, and learned recipes keyed to the process with relative coordinates, UIA anchors and a 4-second hint.
- OCR fallback when a window has a sparse accessibility tree, plus a process-aware semantic context for the open document, tab or site.
- Strict GBNF grammar for writer tool calls, and optional speculative decoding with a draft model when the machine has enough RAM.
- Dynamic multi-monitor DXGI capture that follows the foreground window, including negative monitor coordinates.
- Silent background actions through UI Automation patterns, with visible glide fallback.
- Post-action visual checks after navigation clicks, and a task undo stack with `undo last task` / `desfaz a última tarefa` voice commands.
- Set-of-Mark overlays for the vision model and the `click_mark` tool.
- Adaptive clipboard-safe typing: long or rich text uses a quick clipboard paste with restore; short text types directly.
- Modifier-only key presses and Ctrl+Alt Murmur shortcuts no longer pause a running task.
- Live companion status polling every 25 ms with the current acting step.
- Adaptive waits that settle after dirty rects and the UI tree are quiet.
- Actionability guards for disabled controls and focused fields, with clear messages.
- Retry for transient provider errors (429, 503, network and timeouts) with short jitter, respecting Stop and Pause.
- Local Programs and Steam library entries in the app picker.
- Python sidecar quality checks in CI (pytest, ruff, mypy).
- Catalog validation in CI for `catalog/models.json`, `catalog/hashes.json` and manifests.
- CodeQL static analysis for Rust and Python.
- YAML issue forms for bug reports and feature requests.
- Release provenance attestations for the installer and the update archive.
- Sigstore signature files for `SHA256SUMS.txt` and optional Windows code-signing support in the release workflow.
- Demo GIF in the README.
- `clippy::pedantic` in the workspace lint configuration.
- Split `screen.rs` and `writer/provider.rs` into smaller modules.

### Changed

- README rebuilt as a scannable project front page with a three-way comparison (Murmur, Wispr Flow, Skydive), capability sections, a 60-second quick start and architecture overview. Removed the stale docs-site note and expanded `docs/index.md`.
- Plain-word rewrites for model settings: context window and vision hints now explain what they do without token jargon.
- Sidecar licence metadata now matches AGPL-3.0-only.
- Security policy names supported versions and a 7-day acknowledgement.
- Production crates now reject `.unwrap()` and `.expect()` outside tests.

### Security

- Updated `serde_json`, `url`, `cookie` and `zip` to versions without known advisories reported by `cargo audit`.

## [0.1.0] - 2026-12-20

First public release.

### Added

- Dictation into any app with push-to-talk and hands-free modes, paste/type/clipboard delivery, undo, history, notes, and live captions.
- Cleanup page: filler removal, grammar and punctuation, tone, personal vocabulary, snippets, and optional model-backed rewriting.
- AI Writer at the cursor, with BYOM providers: local GGUF, Ollama/LM Studio/LocalAI, cloud APIs, and CLI agents.
- Murmur desktop co-pilot: local reflex rules, accessibility tree, OCR and vision on demand, on-screen notes, task memory, confirmations, and instant stop.
- Local-first speech recognition with Parakeet, Whisper, Moonshine, and SenseVoice models, Silero VAD, and a bundled engine.
- Windows installer, in-app updates from GitHub Releases, and SHA-256 checksums.
- Receipt-sequenced clipboard paste that restores your clipboard after the target app reads the text, with privacy markers for clipboard history and cloud sync.

### Notes

- Windows 10 and 11 x64. The installer is unsigned, so SmartScreen can show a warning.
- No telemetry. The only automatic network call is the update check.
