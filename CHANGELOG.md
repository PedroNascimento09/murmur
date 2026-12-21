# Changelog

All notable changes to Murmur are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [0.1.2] - 2026-12-21

### Added

- `find_image(query, path?)` searches the web for images, validates and downloads a PNG or JPEG, copies it to the clipboard as an image, and saves it to `Pictures/Murmur` or the chosen folder or file.
- Action chains can start with `plan(steps)` and end with `finish(text)`; step, action and wait budgets are larger (28 steps, 24 actions, 60 seconds).
- `press_key` accepts any key or combination with ctrl, alt, shift or win, and the action tools can scroll with the mouse wheel and drag across windows.
- Screen vision installs on its own after AI Writer setup when no vision model is ready yet, and local writer models warm up while you speak.
- The companion shows a countdown ring while a confirmation waits and stays open on errors.
- A health check overview at the top of Settings links each row to where you change it.

The **Keep a short screen memory** switch in AI Writer settings stays off by default. When off, no background screen capture runs and Murmur captures the screen only for a screen question you ask; when on, the last four frames of the front window stay in memory only.

### Changed

- AI Writer classifies simple writing requests before the tool loop, streams text only for write actions, and returns a `resume` flag from `/write/confirm` so a confirmed chain continues its remaining steps.
- Screen vision is on for every provider by default, with the local vision model as a fallback when a provider call fails; API providers without a key report that they are not ready.
- The AI Writer setup page uses numbered steps, one combined model and vision transfer card, and removes the embedded try panel.
- The Dictation page now holds the microphone choice, polls a started model download until it activates, and the home launch button opens setup when the selected mode is not ready.
- Shortcut reset restores the real defaults, captured keys show in place, and engine settings sit in a collapsed advanced section.
- Companion and island windows use the new companion sizes and no longer force an island resize on every reveal.
- README rewritten as a concise project overview with verified setup and verification steps; removed competitor comparisons and marketing images from the README, and kept the banner and app screenshots.
- The setup scripts keep only the speech model installers that `setup_models.py` exposes, dropping the unused TTS, translation, speaker and streaming installer code.

### Fixed

- Live dictation no longer types the final text a second time when streaming already wrote it into the target app.
- Clicking controls is more reliable: Murmur shows its cursor at the click point, checks the control again after a click, and scrolls hidden controls into view first.
- Model downloads reserve their slot before the worker starts, skip a second click on the same model, and serialize installs so one model cannot overwrite another.
- The speech engine now gets the inference backend and speech detector in its own environment at launch, so changing engine settings no longer mutates process environment variables.
- A settings update that sends only some `intelligence` fields keeps the saved cloud and model cleanup flags. Engine names are validated, an engine change restarts the speech pipeline, and a failed engine switch restores the saved settings.
- Dictation refuses to type, insert or press Enter in focused password fields, including silent actions and live text.
- The local API checks a valid token before the wrong-token lockout, so a valid request is never blocked by failures from another client.
- Update and AI Writer commands refuse paths and arguments that could break out of Windows batch or Unix shell quoting.
- The updater creates its temporary script with an unpredictable name and exclusive creation, and refuses install paths with shell metacharacters.
- The packaged speech engine now includes every setup script and the model hash catalog it needs to download models.
- The release workflow signs binaries, the installer and then generates `SHA256SUMS.txt`, and it runs the full CI checks before publishing.
- The catalog now marks only models with a validated manifest as `verified`, aligns Parakeet v3 languages with its manifest, and validation checks hashes, manifests and unbuilt notes.
- Checking for a screen question no longer starts a background capture unless **Keep a short screen memory** is on.
- Settings no longer mutate the process environment to change dictation language; the engine always starts with automatic language detection.
- Companion watcher no longer pauses a running task on typing alone or on Murmur’s own window, so the dot stops staying on **Needs a look** after speech.
- Speech recognition sends `auto` to the engine on every dictation. Whisper models detect the language from the audio; Parakeet v3 accepts the languages its manifest declares (pt-PT, en, es, fr, de, it; pt-PT validated). An explicit `x-dictate-language` header still pins a language.
- Mixed-language sentences and mid-sentence language switches keep every language the model supports: cleanup uses `und` for ambiguous fillers, and spoken punctuation commands apply for each detected language.
- The transcript language guess covers 26 language codes and their scripts (Latin, Cyrillic, Greek, Arabic, Devanagari, Han, Kana and Hangul).
- AI Writer recognises every language in a mixed request and is told to keep each part in its spoken language.
- Companion VAD waits 1100 ms of silence instead of 700 ms, discards filler-only transcripts, and accepts stop phrases in Portuguese, English and Spanish.
- Automatic dictation cleans the transcript after language detection, so language-specific fillers and self-corrections apply while ambiguous words such as `um` stay in mixed sentences.
- Turning off **Fix punctuation & casing**, **Remove filler words** or **Preserve code & technical terms** now affects punctuation, casing and filler removal in both the sidecar and Rust cleanup.
- Changing the voice model, inference backend, speech detector or CPU-only compute applies without restarting Murmur; the island no longer runs smart cleanup twice, and the duplicate Compute selector is gone.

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
