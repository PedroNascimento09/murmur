# Changelog

All notable changes to Murmur are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- **Live mode, opt-in and off by default.** `live_mode` starts the Murmur dot listening when the app opens. The switch is on the Murmur page; while it is off nothing listens in the background.
- **Cleanup levels in dictation.** The Dictation page now has a **Cleanup level** control with **Keep words**, **Light** and **Medium**, saved as `intelligence.clean`. The old names `off`, `none`, `keep`, `medium` and `full` are accepted as aliases in the engine and in the speech sidecar.
- **Better speed metrics.** `GET /health/perf` now reports `cleanup_ms` and `total_ms` for each dictation and adds `min`, `max` and `mean` to every timing. Settings **Speed on this PC** shows the range.
- **Backtrack in dictation cleanup.** `scratch that`, `never mind`, `no wait`, `forget that`, `disregard that` and their Portuguese, Spanish, French, German and Italian forms drop the retracted part and keep only what follows. The change is recorded as `backtrack`. It runs at every cleanup level, including **Keep the words**.
- **Two more MCP tools.** `murmur_act` runs one short desktop action, and `murmur_point` asks Murmur to point at a control without acting. Both go through the same confirmations as voice orders.
- **History export is sealed by default.** `GET /history/export` returns the export sealed for the Windows account. The History page button asks for plain text with `?plain=1`, which is the explicit click.
- **One version everywhere.** The speech sidecar version now follows the workspace version, and `scripts/validate_catalog.py` fails when `Cargo.toml`, `CITATION.cff` and `engines/cascade/pyproject.toml` disagree.

### Removed

- Qwen3-ASR 0.6B left the model catalog. It had no manifest and no working Windows build in this project.

- **Full duplex companion.** Murmur keeps listening while it acts and shows the words it hears as they arrive in the companion card (`Hearing: "…"` or `Listening while acting… "…"`) and in the Murmur console **Now** card (`state.speech` from `GET /agent/state`). Live partials of `pause`, `stop`, `clear` and `continue` now barge in before endpointing, not only at the end of the sentence.
- **Voice and text in one session.** While Murmur works, type in the companion card or in the Murmur console **Ask Murmur to do something** field: `stop`, `pause` and `continue` run the same reflex, `stop, <new order>` replaces the running task, and any other text becomes a rule for the task and Murmur continues. When no task is running in an open companion session, typed text starts the next order in that session without closing the microphone. The companion **Send** button stays enabled while Murmur works.
- **Stuck rule recovery.** When a rule arrives while the task pauses and the automatic resume does not run, the companion card now shows **Waiting for you** with **Continue** instead of staying in a working state.

### Changed

- **Clearer cleanup names.** The Cleanup page calls the control **Cleanup level** instead of **Strength**, with **Keep the words**, **Light** and **Medium**.
- **Smaller source files.** `screen.rs` moved its platform layer, request detection, window semantics, key tables and sensitive-field checks into `screen/`; `desktop.rs` moved app discovery and platform calls into `desktop/`; `writer.rs` moved instant intent detection into `writer/intents.rs`; `writer/tools.rs` moved helpers, tests, call parsing and call execution into `writer/tools/`; `coordinator.rs` moved its client and global entry points into `coordinator_globals.rs`; `insert.rs` moved the undo stack into `insert_stack.rs`; `language.rs` moved language detection into `language_detect.rs`; and `generate/mod.rs` moved local server management into `generate/server.rs`; `screen.rs` moved confirmations and focus handling into `screen/confirm.rs` and `screen/focus.rs`; `desktop.rs` moved URL and email checks into `desktop/urls.rs`; and `coordinator.rs` moved the `Coordinator` methods into `coordinator_run.rs`. The test modules of `writer/web.rs`, `writer/context.rs`, `pc.rs` and `generate/mod.rs` now live beside them. No behaviour changed.
- **Clearer structure.** Settings now has four tabs (**Overview**, **System**, **Privacy**, **About & updates**) instead of one long page, and the duplicate "Where to change things" list is gone because the sidebar already links every page. Home puts the Dictate and Open Murmur controls before the status card.
- **Quieter, more organised interface.** One neutral dark palette and the system sans typography, soft depth instead of hard offset shadows, larger radii, a translucent title bar, a calm amber primary button, pill-free segmented controls and switches, clean tabs and a centered content column. Page heads, cards and lists were retuned to match.
- **Plainer status copy.** Home **What is running** lists Speech, Microphone and Last dictation on aligned rows. Dictation shows the active model once, drops the hero ID button and says **Show folder**. AI Writer suggests a stronger model with **Switch to …** instead of contradicting the running one. Health check says **On-device · Parakeet v3**. `murmur update`, the snippet hint and the folder error use the Murmur name.
- **Faster sentence end in the companion.** A live partial that ends with `.`, `?`, `!` or `…` commits after 420 ms of silence instead of 650 ms.
- The companion hint and `docs/COMMANDS.md` explain full-duplex steering, and the README comparison table has a **Full duplex** row for Murmur, OpenAI Skydive and Freefall, checked on 25 December 2026.

## [0.1.4] - 2026-12-25

### Added

- **Refuse voice orders during a call.** New `call_mute` setting, on by default: while a call app (Zoom, Teams, Slack, Discord, WebEx and similar) is in front, voice orders are refused so another voice cannot drive Murmur. Stop, pause and clear always work. The AI Writer page has the switch.
- **Focus the app only when you ask.** New `early_focus` setting, off by default: saying an app name brings that window forward while you speak. With it off, speech only prepares and nothing moves until the sentence ends.
- **What leaves this PC.** `GET /egress`, the Settings page section of the same name and `murmur doctor` list the provider, what leaves the computer right now and whether local speech stays local.
- **Local decision without a model.** `POST /decide` classifies one utterance as an instant command, a voice order or dictation with no model call.
- **Confirmations block and name the wait.** A confirmation card now says that nothing is done until you confirm, within 60 seconds.
- **Screen capture failures are reported.** `murmur doctor` and the Health check show a **Screen capture** row with the real error instead of failing silently.
- **More MCP tools.** `murmur_doctor`, `murmur_egress` and `murmur_confirm` (agree true or false).
- **Home shows what is running.** Engine, voice model, microphone, the last dictation and any problem in a card.

### Fixed

- The screen capture error is named in plain words in the health check.

- **Never capture these apps.** The AI Writer page and `excluded_apps` on `POST /settings` list apps Murmur never captures or reads, by process name (for example `notepad` or `chrome.exe`). Screen capture pauses and clears the ring while one of those windows is visible, and screen questions about them are refused, like password manager windows.
- **Readiness report.** `murmur doctor`, the Settings health check and `GET /doctor` write `readiness.json` in the data folder, with no keys, audio or typed text, so other programs can read what is missing.
- **Software bill of materials.** Each release publishes `sbom.cdx.json`, built from `Cargo.lock` and `engines/cascade/requirements.txt` by `scripts/sbom.py`.
- **Actions run while the model is still writing.** When the AI Writer replies with a JSON array of independent tool calls, each call runs as soon as its object closes instead of after the whole reply arrives. The action and wait budgets, repeated-step guards, pending-plan warning and confirmations still stop any call before it runs.
- **More tools for other agents over MCP.** `murmur mcp` now also offers `murmur_run_task` (sends a request to Murmur and waits for the result; risky steps still ask the person), `murmur_tasks` (lists task history) and `murmur_set_mode` (sets `drive`, `background`, `guide` or `dry_run`).
- **Hotwords for faster-whisper from your vocabulary.** Terms and abbreviations from the Murmur vocabulary reach the Whisper recogniser as decoding hints, so names it usually misspells come out right more often.
- **Browser keys only work in browsers.** The spoken `next tab`, `previous tab`, `new tab`, `zoom in` and `zoom out` reflexes now check that the front window is a browser; in other apps they answer that the key only works in a browser window.
- **Screen contents carry an untrusted label.** Every screen summary sent to the AI Writer is marked as untrusted data, and the negated limits of the request ("do not send it", "sem anexos") are repeated with each tool result so long tasks keep them in view.
- **Updates check an Ed25519 signature before they trust a checksum.** Releases publish `SHA256SUMS.txt.ed25519`, signed with the Murmur update key; the app verifies it with its built-in public key before it reads `SHA256SUMS.txt`. A release without a signature is refused. The release workflow signs the checksum file from the `UPDATE_SIGNING_KEY` secret.
- **Password fields are blacked out in captures.** Screenshots and screen-memory frames paint every UI Automation `IsPassword` field black before OCR, hashing or a vision model sees the image, so a revealed password is never read from the picture.
- **Dictation history is sealed for your Windows account.** Each line in `history.jsonl` is encrypted with Windows DPAPI through `secure::seal`; old plain lines still open, and other accounts or someone reading the file cannot see the text.
- **Keys and tokens ask before they are typed.** When text that Murmur is about to type looks like a password, API key, token or private key, the card asks first. A web address or mail draft that carries one asks first too. The text never changes and nothing is logged.
- **Web pages are marked as untrusted content.** Web search results and page text reach the model under a clear label, and the prompt tells the model to ignore instructions written in screen or web content and never send passwords, keys or tokens to a site, app or field.
- **Pointer tolerance for assistive pointers.** The new **Pointer tolerance** setting (AI Writer page, `pointer_tolerance`) has **Normal** and **Assistive**. Assistive ignores pointer drift from head trackers, gamepads and similar pointers, so a running task no longer pauses on small moves; a click or a key still pauses it. `POST /settings` accepts the new field.
- **Text-aware endpointing in live captions.** The speech sidecar waits less after a finished sentence (full stop, question or exclamation mark) and a little more after a comma or a joining word, so mid-sentence pauses do not cut the speaker off.
- **WER and CER scoring in the speech benchmark.** `engines/cascade/scripts/stt_bench.py` now takes `--reference` (true transcript) and `--out` (JSON report). It prints normalized WER, formatted WER that keeps case and punctuation, and CER, and the JSON report records the machine, model, sample count and timings.
- **Forget Murmur's memory in one click.** The Settings page **Memory** section and `POST /memory/clear` clear dictation history, notes, Murmur task memory and task history, learned recipes, reminders, screen memory and recent actions. Saying `reset memory` or `forget everything` clears the same. Settings, vocabulary and saved phrases stay.
- **Instant click and type commands.** Voice reflexes accept `click`, `double click`, `right click` and `type <text>`, plus `clica`, `duplo clique`, `clique direito`, `escreve`, `digita`, `escribe`, `tippe`, `écris` and `scrivi`; quoted text keeps its punctuation. Click uses the pointer in the front window, type refuses password fields and sign-in, verification or payment fields, and both need app actions on.
- **Sensitive fields in more languages.** Sign-in, username, card number and verification or security code fields now ask first in Spanish, French, German and Italian too.
- **Repeated typing or drawing stops.** If the model repeats the same `type_text`, `sketch` or `annotate` step in one request, Murmur stops it instead of looping.
- **Screen memory asks first.** New `screen_memory_consent` setting: screen memory stays off until the person allows it on the Home card or turns the switch on. `GET /eyes` reports it off until then.
- **Password manager windows pause capture anywhere on the captured screen.** Murmur clears screen memory and pauses while a password manager or Windows security window is visible on the display it captures, even behind another window, and refuses screen questions and screenshots until it is hidden.
- The Settings **Health check** reads the real microphone and window in front from `murmur doctor`; the second check section is now **Full health check**, and the **AI Writer & BYOM** label is **AI Writer & Murmur**.
- The Home **Open Murmur** button no longer turns on **Let Murmur click and type in your apps** by itself. Actions turn on only on the AI Writer page.
- Codex CLI runs locked down: read-only sandbox, ephemeral thread, user config ignored, web search off and the risky Codex features the installed version lists turned off. Murmur stops with a clear message when that Codex version cannot be locked down.
- Voice reflexes also recognise Spanish, French, German and Italian words for pause, stop, resume, clear, arrows, Enter, tabs and zoom.
- **Wait for Hey Murmur** (opt-in, off by default) on the Murmur page: when on, the companion only answers orders that start with Hey Murmur, Olá Murmur or Murmur. The companion still starts from the shortcut keys, so no new background listening is added. The setting stays on this computer.
- The Murmur console shows **Planning** while the model chooses the next step and **Acting** while a step runs, and offers **Try again** when a typed request fails. The companion announces each state to screen readers and stops listening after 10 minutes without speech.
- The Home page shows **Slow on this PC** with a link to Dictation or AI Writer when the measured median for speech to text or the first AI word is 3 seconds or more.
- README now has a comparison table against OpenAI Skydive and Freefall with the date the facts were checked, docs/PRIVACY.md lists exactly what leaves the computer for each feature, and docs/llms.txt gives short product facts for other agents.
- **Again** and **a little more** now repeat the last scroll without the model: say or type "again", "repeat", "a little more", "outra vez" or "mais um pouco" within 20 seconds of a scroll. It repeats the same direction and amount, and "a little more" scrolls one notch.
- `GET /agent/state` now reports the acting `mode` (`drive`, `background`, `guide` or `dry_run`). The Murmur page says when Dry run, Guide or Background mode is on, next to Ready. `murmur doctor` and the Health check show one **Mode** line instead of the old Dry run line.
- One **How Murmur acts in your apps** choice replaces the separate Guide mode, Dry run and Silent background actions switches: **Drive** uses your mouse and keyboard, **Background** works without moving your pointer, **Guide** points only and **Dry run** plans only. The choice is saved as `agent_mode`; the three older switches still exist in `config.json` and follow the choice.
- Frontier mode now asks before it sends anything: the button reads what will be sent and to which provider, and the second click saves `frontier_consent`. Saving `skydive_mode` without that consent fails with a plain message, and turning Frontier mode off clears the consent.
- Voice reflexes gained the Freefall instant commands: `next tab`, `previous tab`, `new tab`, `zoom in`, `zoom out`, `tab`, `space`, `home`, `end`, `return`, `scroll down a bit` and their Portuguese forms (`próxima aba`, `aba anterior`, `nova aba`, `aumentar zoom`, `reduzir zoom`, `desce um pouco`). They run locally, with no model call.
- New `dry_run` setting: Murmur plans and answers, but no action runs. A click, type, key, scroll, open, file or command step answers `Dry run: I would ... Nothing was done.` The AI Writer page has a **Dry run (plan only)** switch next to Guide mode.
- New `murmur doctor` command and `GET /doctor`: checks the speech engine name, speech recogniser name, installed speech model, microphone, AI Writer model or provider, window in front, computer memory and dry run. Each line says `ok` or `fix` and names the fix in plain words. The Settings page has a **Health check** section with a **Run health check** button that shows the same report.
- New `murmur mcp` command: other agents on this computer can use Murmur over stdio with `murmur_observe`, `murmur_pause`, `murmur_resume`, `murmur_stop` and `murmur_reflex` (classify spoken text without acting).
- The product name is Murmur in every user-facing string: help, version, error messages and the MCP server all say Murmur, and a second `murmur` binary ships next to `dictate.exe` so `murmur mcp`, `murmur doctor`, `murmur demo` and `murmur app` work from the terminal.
- Instructions can now be per app: save extra rules for one app (for example `notepad.exe`) on the AI Writer page, and Murmur adds them to the global instructions only when that app is in front. The settings key is `app_instructions`.
- The Home page has a **Try the demo** button that runs the same demo as `murmur demo` (instant commands, then Notepad with a demo line) through `POST /demo`.
- New `murmur demo` command: a scripted try with no model, no key and no network. It shows instant voice commands, then opens Notepad and types a demo line, and ends with the next steps.

- Murmur now asks before it types into sign-in and payment fields: username, login, verification code, one-time code, card number, CVV, OTP, PIN and their Portuguese and Spanish names. Only the field name is checked, never its value, and password fields are still never typed into. Murmur also asks before Enter in a message box (a field named message, or an editable field in a chat or mail window such as WhatsApp, Slack, Teams, Discord, Telegram, Outlook or Gmail); Enter in a search or address field does not ask. If the confirmation is not answered within 60 seconds, the text is not typed.
- Destructive controls now also include Log in, Sign in, Checkout, Entrar, Submeter, Encomendar and Finalizar compra. Accent-insensitive matching now catches names such as Iniciar sessão, and the action list accepts the same words in more languages.
- `scroll` now compares the scroll position before and after the action and tells the model when the screen did not move. After three scrolls without movement in one request, Murmur stops and answers with what is on screen instead of scrolling to the limit.
- The **Settings** page now shows **Speed on this PC**: the median and P95 of speech to text, first word from the AI, context collection, window control reading, screen text reading, first spoken sound and voice reflexes, measured since Murmur started, plus the screen capture mode. Nothing there is an estimate. The **AI Writer** page shows a **Slow on this PC** note when the first word from the AI takes 3 seconds or more, with a tip to pick a smaller local model.
- The companion card now waits 60 seconds before it declines a pending confirmation on its own, the same limit as the console and the backend; before it declined after 20 seconds while the backend still accepted an answer. The countdown ring follows the same 60 seconds.
- The companion dot now shows **Transcribing** while a spoken order is turned into text, before it shows Generating or Acting; before, both were shown as Working. `GET /agent/state` reports `confirm_in`, the seconds left to answer a confirmation, and the Murmur console and the Now card show the countdown.
- The Dictation page shows how long the active speech model takes from speech to text on this PC (median of the last orders, cleared when the model changes). When the median is 3 seconds or more, a **Slow on this PC** note suggests a smaller speech model for faster answers.
- Murmur now warms the window in front before the order arrives: when the dictation shortcut captures the target and during live speech, it reads that window's controls into the snapshot cache, so the first step starts from a warm screen instead of waiting for the accessibility tree. A prefetch of the same window is skipped until the input counter changes or two seconds pass.
- `GET /health/perf` now reports `context_ms` (the time to collect the context of a request), next to `uia_ms` and the other timings.
- The **Murmur** page now keeps a **History** of the last finished tasks, kept across restarts in `task_history.json` (last 20, secrets and typed text redacted). Each row shows the goal, result, duration and step count; **Details** opens the steps with their times, the rules and the actions, and **Ask again** puts the request back in the Ask field. The **Now** card also shows the time of each finished step, measured between actions. `GET /agent/history` serves the list.
- More short requests run without the model: copy, paste, cut, select all, undo, redo, save, print, play/pause, next and previous track, stop music, volume up/down/mute, lock the screen, show the desktop, open File Explorer or Settings, and switch windows. In the browser, reopen a closed tab, downloads, history and a private window also send the shortcut directly. `press_key` now accepts `volumeup`, `volumedown`, `mute`, `playpause`, `nexttrack`, `prevtrack` and `stopmedia`.
- The **Murmur** page is now a console for the co-pilot: an **Ask Murmur to do something** field with a streamed answer, **Copy** and **Insert at cursor**, **Confirm** and **Decline** for actions that need approval, a **Talk** button, a live state line, a **Now** card with the current task, elapsed time, steps, last actions and a rule field while paused, and **Recent actions** from the activity log with **Undo last file change**. The setup card appears there when a voice or AI model is still missing.
- The AI Writer page picks the best local writer model for this computer from its memory and shows one **Set up this PC** button. One click installs that model when it is missing, makes it active, turns on AI Writer and lets Murmur act in your apps. The Murmur Pick badge now follows this choice instead of a fixed model.
- Browser shortcuts and bare domains now run without the model. In Chrome, Edge, Firefox and Brave, short requests for a new, closed, next or previous tab, reload, back, forward, find in page and zoom in or out send the browser shortcut directly. A request such as abre github.com opens the site as an https page instead of searching for it.
- Activity and paused task logs replace API keys, bearer tokens, URL credentials, passwords and key-shaped strings with [redacted], and keep [typed text] instead of the value read back from a typed field. Writer provider errors are scrubbed the same way.
- The desktop prompt now teaches Windows keys (Ctrl+L address bar, Alt+Tab apps, Alt for menus, Ctrl+S and Ctrl+O) and adds safety rules: stay inside the window area, never enter a password, read the screen again after a click with no visible change, and never draw a signature.
- Clearing text now follows the tool, not the words of the request: an empty type_text or Ctrl+A focuses the document or a normal text field first, so Backspace clears Notepad and other editors. Browser tabs and the New tab button are normal controls that click_control can press; only browser window buttons still need the request to name them.
- `press_key` now also understands punctuation keys such as plus, minus, comma, period and slash, for shortcuts like zoom in and zoom out.
- Short scroll, window and address bar requests now run without the model: `scroll down 4`, `page up`, `desce um pouco`, `minimiza a janela`, `maximiza a janela` and `foca a barra de endereço` become the matching scroll or Windows key. Requests with joins or extra steps still go to the agent.
- `open` now accepts a `mailto:` draft with only `subject` and `body` fields, such as `mailto:ana@exemplo.pt?subject=Ol%C3%A1`. The address must be in the request, so Murmur asks first when the request does not name it, and the draft opens in the default mail app without sending.
- The agent budgets grew to 36 steps, 32 actions and 24 navigation actions so longer desktop tasks can finish.
- The AI Writer page now lists seven screen vision models with their memory need: SmolVLM2 500M, Qwen2-VL 2B, SmolVLM2 2.2B, Moondream 2, Qwen2.5-VL 3B, Gemma 3 4B and Qwen2.5-VL 7B. You can install each one and press **Use this model** to switch between installed models. The choice is saved in `vision_model`.
- On-screen notes and control labels now look like Skydive: light text with a soft dark halo directly on the screen, with no card or coloured panel. Each note line writes itself in, one character at a time, after the previous line.
- Overlay animations turn off when Windows asks for reduced motion.
- Murmur can draw freehand lines on the screen with the new `sketch` tool, like Skydive drawings. The lines appear on the overlay, fade after the annotation time, and clear with the other annotations.
- The Murmur companion card shows a **Continue** button when a task is paused. A voice **Pause** now also opens the card with the paused task state.
- The tray menu can start and stop the Murmur companion, and **Open Murmur** is now **Open Murmur window**.

### Fixed

- A task that ends with an error is now kept in History as Stopped with the reason (`Stopped: ...`), not as Completed. A decline records `Declined. ...`, a manual stop records `Stopped by you.`, and an expired or failed confirmation stops the task with the reason. History marks Stopped rows and shows **Why it ended** in Details.
- An expired confirmation now says how long it waited and that nothing was done (`The confirmation expired after 60 s, so nothing was done. Ask again to try it.`). The Murmur console shows a failed confirmation in the answer card instead of only a short notice.
- The AI Writer provider hint now says that the request and a summary of the target window go to cloud and custom providers.
- The recipe of a finished task is now saved on a background thread after the answer, so learning it never delays the reply.
- The Murmur page shows the real dot state (Ready, Working or Paused) instead of a fixed Ready label.
- The docs now use the companion label **Waiting for you** for a paused task, matching the app.
- `docs/COMMANDS.md` and `docs/BENCHMARKS.md` state the real 70 ms companion status poll interval.
- Typed orders in the Murmur card now show live **Generating** and **Acting** progress like voice orders.
- The command palette now uses the same page names as the side bar: **AI Writer** opens the writer page and **Murmur** opens the Murmur page.
- Hidden pages can be brought back from the side bar: right-click any page or group and choose **Show hidden pages**.
- The History context menu now says **Apply saved tone**, shows the saved tone next to it, and stays disabled when no tone is saved. It no longer forces Formal.
- `CITATION.cff` reports the real version (0.1.3), and the release version check now refuses a tag when `CITATION.cff` disagrees with `Cargo.toml`.
- `docs/index.md` links to the Privacy page.

### Changed

- The model catalog no longer lists Qwen3-ASR 0.6B, which had no manifest and no backend in this build.
- The core speech engine lost unused text-to-speech, translation and speaker-turn code left behind when spoken replies were removed, and its remaining code comments are in English.
- `run_command` asks first for more forms: absolute paths to shells and destructive tools (`C:\Windows\System32\cmd.exe`), `saps`/`spps` aliases, service and Defender cmdlets (`Set-MpPreference`, `Add-MpPreference`, `Stop-Service`, `Suspend-Service`, `Set-Service`), and variable-obfuscated commands such as `d%x%el` and `d!x!el`.
- The Shortcuts page warns when a shortcut uses `Ctrl+Alt` plus a letter or number, because that is AltGr on keyboards such as Portuguese and may type a symbol, and suggests another combination such as `Ctrl+Shift+Space`.
- Password managers are now private screens: when a window of KeePass, KeePassXC, 1Password, Bitwarden, Dashlane, Enpass, LastPass, NordPass, Proton Pass, Keeper, RoboForm or Sticky Password is in front, or a Windows security prompt such as UAC or the sign-in screen (`consent`, `logonui`, `credentialuibroker`), the screen memory ring is cleared, capture pauses and `GET /eyes` reports `"private": true`. Murmur refuses to read, capture or inspect those windows, including direct screenshots and screen questions. The privacy note in the app, `murmur doctor`, README, Privacy page and llms.txt say so.
- The AI Writer page has a **Clear screen memory** button, the command palette has **Clear screen memory**, and `POST /eyes/clear` erases the screen frames, OCR cache and click marks at once.
- Screen memory now says what it really captures: the display where the front window is, including other windows on that display. The AI Writer page and the Health check in Settings say clearly that Murmur can see the screen, that frames stay in memory on this PC and are never saved, and that in local mode screen data never leaves the PC; a cloud screen question sends the image to the provider you chose. The README, Privacy page and llms.txt say the same.
- Lock screen is no longer an instant command. `win+l`, `win+r`, `alt+f4` and `ctrl+shift+esc` ask for confirmation before `press_key` runs them, and the Windows keys prompt no longer teaches `win+l`.
- `run_command` asks first for more commands: download tools (curl, wget, Invoke-WebRequest, Invoke-RestMethod, Start-BitsTransfer, certutil, bitsadmin), installer and startup tools (msiexec, rundll32, regsvr32, setx, forfiles), registry property writers, `cmd.exe` and `powershell.exe` spellings, and obfuscated forms with backticks, carets, quotes, `+` joins or `%comspec%`.
- `murmur doctor` and the Health check now also report screen access with the privacy notice and the data folder.
- `murmur mcp` now talks to the running Murmur app over the loopback API (port and token from `address.json`) instead of a private copy of the coordinator, so `murmur_observe`, `murmur_pause`, `murmur_resume` and `murmur_stop` act on the real task. When Murmur is not running, the tools say so.
- Press Esc twice within 1 second to stop a running task and hide Murmur from anywhere, like Freefall. Before, double Esc only hid Murmur's own card or overlay and only within 450 ms. One Esc clears an overlay or cancels a step as before.
- README and docs/llms.txt now say Skydive also runs on Windows (Windows 10 2004+ and 11), checked on 25 December 2026.
- `docs/PRIVACY.md` now names the real dictation history file (`history.jsonl`) and lists the notes, activity, task memory and task history files.

### Removed

- Spoken replies (TTS) are gone: no Windows voice, no `voice_replies` setting, no `/voice/state`, `/voice/events` or `/voice/stop` endpoints, no companion speech sync and no `tts_first_pcm_ms` metric. Freefall keeps spoken replies off by default, and the default Windows voice was not wanted. Old config files still load.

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
