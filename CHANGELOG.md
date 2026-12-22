# Changelog

All notable changes to Murmur are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.3] - 2026-12-22

### Added

- **Murmur Pick** marks the models Murmur suggests: Parakeet v3 for dictation, Qwen3 4B for AI Writer and the recommended screen vision model for this computer. Local models that read screenshots now keep a Vision badge in the AI Writer list.
- `scripts/osworld_harness.py` runs numbered desktop tasks against a running Murmur and reports success rate, time to the first action and total time per task. It saves the full report as JSON. No task run is recorded yet; add rows to `docs/BENCHMARKS.md` only after running it.
- **Frontier mode** on the AI Writer page sends screen and voice to the chosen cloud provider instead of a local model. It needs a cloud provider and is off by default.
- **Your instructions** on the AI Writer page adds a short text to every writer and Murmur request.
- Cursor speed now has three levels: **Deliberate**, **Normal** and **Fast**.
- The screen vision model starts loading while you speak in Frontier mode, so the first screen question does not wait for the load.

### Fixed

- `docs/COMMANDS.md`, `docs/PRIVACY.md`, `README.md` and the Settings health row now match the code: screen memory is on by default and keeps 30 frames in memory, a batch takes up to 16 quick actions, and cursor speed lists Deliberate, Normal and Fast. The CI catalog job also runs the OSWorld harness tests.
- Live captions now trim silence with the fast energy check and skip the neural voice gate on each preview tick; the final dictation keeps the neural gate.
- Live captions now decode only the words that are not yet agreed: once words are confirmed, their audio leaves the window, so each tick reads a short tail instead of the whole phrase. The island asks for a fresh preview every 500 ms.
- Live typing now types only the words that were added, instead of deleting and typing the whole sentence again on every update.
- The island draws the microphone wave at most once per animation frame, and reuses the settings read when the microphone opened.
- A dictation is added to the end of the history file instead of rewriting the whole file each time.
- Settings are reused while the file is unchanged, so one dictation no longer reads the system credential store several times.
- The screen watcher resumes 450 ms after an action instead of staying quiet for 30 seconds, so a window change pauses a task right away.
- The intent router call can only generate the short JSON answer it needs.
- The speech engine no longer decodes silent audio on every live caption tick. It decodes only after new speech arrives, so long pauses do not keep the engine busy.
- The Settings health check now shows the microphone in use and the last dictation, with a link to each page.
- The web page now removes the session key from the address bar after first load.
- `dictate undo` now reads the running address as JSON instead of splitting text by hand.
- Undo now deletes one character per backspace, so emoji are not deleted twice.
- Italian spoken punctuation commands now work (Parakeet v3 declares Italian).
- Recordings up to 1800 seconds now pass the HTTP body limit and the speech engine payload limit; before, anything longer than about 13 minutes failed.
- The Python speech engine now refuses oversized audio payloads and no longer blocks dictation to unload idle models.
- The Sounds setting and the short start, done and error tones are removed; Murmur runs silently and old config files still load.
- `docs/COMMANDS.md` now matches the real task limits (28 steps, 24 actions, 20 navigation actions, 60 seconds of waits), the real `press_key` keys, the 500 ms live typing cadence and the default screen memory.
- Writing to a file that already exists now always asks for confirmation before it is replaced.
- The speech engine health check no longer sends a `hello` before every request and no longer restarts the engine when a model is still warming up. The first dictation after launch no longer kills and reloads the engine.
- Automatic dictation now asks the engine for the words only; the second cleanup pass on the engine side is gone.
- The island now says **Loading model…** when the voice model is still warming up, and has plain error messages for unreadable or empty audio.
- The Home, Welcome, Companion and Shortcuts pages now show the real default shortcut `Ctrl+Alt+D`, and the copy shortcut is shown as unset until you set one.
- The island now waits until its page has loaded before it runs a command. A tap or a hold can no longer get lost and leave the island hidden or stuck.
- Island errors wrap to three lines and stay visible for 6.5 seconds instead of being cut to one line for 4 seconds.
- The settings route reads the login entry once and caches it for 10 seconds. It started two `reg` processes on every page open.
- The cleanup page no longer waits for the local AI server search before it paints, and the provider status is cached for 30 seconds instead of starting Python each time.
- The main window clears direct click handlers when it changes page, so old handlers do not run on a new page.
- The Dictation page hides the less used audio options under More options, and its language text is shorter.
- Error messages for a disabled dictation, unreadable audio and a long recording are now plain sentences with an action.
- The island now opens the microphone while it asks the engine to begin, instead of one after the other. The recording starts sooner.
- The Murmur dot now sends only the new audio to live captions. Before, it sent the last few seconds again every 450 ms, so the engine re-transcribed the same speech and held the engine busy before the final sentence arrived.
- The dot closes a sentence after 650 ms of silence when live words are already there (1000 ms otherwise) instead of always waiting 1100 ms.
- The dot warms the writer and its prompt cache when listening starts, so the first order does not carry the model load.
- The dot starts capturing the target window before the final transcription, in parallel, instead of after it.
- The dot shows the answer as it streams in the companion card and asks for agent state 14 times a second instead of 40.
- A clear writing request ("write a poem", "traduz isto") goes straight to the writer and skips the model router call. Requests that name a field, file, window or app still go to the router.
- With cleanup off, the engine no longer runs the cleanup pass on the sidecar or the cleanup rules in Rust. Words come back as spoken.
- Stop in the dot during Generating or Acting now ends only the current order and keeps listening; the Stop button stays visible, and the companion shortcut stops the turn the same way. A stop during transcription no longer lets the old sentence start a turn.
- If the model calls finish while the plan still has pending steps, Murmur sends the plan back once and asks for the next step. It does not accept a done answer while planned steps are open.
- The writer copies selected text with Ctrl+C only when the order points at it ("isto", "traduz", "reescreve", "make it more formal"). Other orders skip the copy and its wait.
- The writer reads the target window once for both the accessibility brief and the semantic line, instead of twice.
- The accessibility walk now runs in parallel with the rest of the turn context (selection, clipboard, language, memory) instead of after it, so the first model call starts sooner. The language list is built once per turn instead of twice.
- A screen question now warms the local vision server while you are still speaking, so the first visual answer does not pay the model load afterwards.
- The screen watcher (the last four frames of the front window, in memory only) is now on by default, like a constant eye on the screen. The **Keep a short screen memory** switch in AI Writer settings turns it off; existing settings keep the choice already saved.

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
