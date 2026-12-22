# Murmur Command Guide

This guide lists the voice commands, tools and provider setup that Murmur 0.1.3 supports on Windows 10 and 11 (x64). It follows the source code in `crates/dictate-cli/src/reflex.rs`, `writer/tools.rs`, `coordinator.rs`, `writer/provider.rs` and the web client in `crates/dictate-cli/web/src/parts/`.

Murmur has three working modes:

| Mode | Entry point | Purpose |
| --- | --- | --- |
| Dictate & Post-Processing | Dictate shortcut (`Ctrl+Alt+D`) or hands-free shortcut (`Ctrl+Alt+Shift+D`) | Turn speech into text, clean it, and insert it into the focused app. |
| AI Writer | Murmur shortcut (`Ctrl+Alt+M`) with a text request, or the AI Writer page | Write, rewrite, translate, summarize or reply at the cursor. |
| Murmur Desktop Co-Pilot | Murmur shortcut (`Ctrl+Alt+M`) with a task request | Read the screen, annotate, click, type, use files, run PowerShell, search the web and keep task memory. |

All three modes are separate from each other. Dictation never triggers agent actions, and AI Writer and Murmur share the same listening shortcut and the same configured model provider.

## 1. Quick Start Cheatsheet (Top 10 Commands)

Use these commands first. They cover the main surfaces in about one minute.

| # | Command or shortcut | What happens | Mode |
| --- | --- | --- | --- |
| 1 | Hold `Ctrl+Alt+D`, say “Good morning, thanks for the update.”, then release | Dictates while you hold the shortcut and inserts the cleaned text into the focused app. | Dictate |
| 2 | Press `Ctrl+Alt+Shift+D`, speak, then press it again | Hands-free dictation: starts recording without holding keys and transcribes when you stop. | Dictate |
| 3 | With Murmur listening, say “Write a short reply to this email.” | AI Writer drafts the reply and inserts it at the cursor, or shows a draft for confirmation. | AI Writer |
| 4 | Say “Rewrite this in a formal tone.” | Rewrites the selected text or nearby context and inserts the result at the cursor. | AI Writer |
| 5 | Say “Translate this to English.” | Translates the selected text or request content into English and inserts the result. | AI Writer |
| 6 | Say “Circle the Save button.” | Draws a circle annotation around the named control in the front window. | Co-Pilot |
| 7 | Say “Write on screen: the meeting starts at ten.” | Shows a floating, click-through note over the app. | Co-Pilot |
| 8 | Say “Open Notepad and type hello.” | Opens Notepad, places the request in its text field and types the text. | Co-Pilot |
| 9 | Say “Where is the Save button?” | Checks the screen and returns the target location using the accessibility tree, vision or OCR. | Co-Pilot |
| 10 | During a task, say “Pause”, “Clear” or “Stop”; after a pause, say “Continue” | Fires a local voice reflex without calling the model. Say “Stop listening” to end the companion session. | Reflexes |

## 2. Mode 1: Dictate & Post-Processing

### Push-to-talk and the Dictate island

The default shortcuts are:

| Action | Default shortcut | Config field |
| --- | --- | --- |
| Dictate (push-to-talk or tap) | `Ctrl+Alt+D` | `shortcut` |
| Hands-free dictation | `Ctrl+Alt+Shift+D` | `hands_free` |
| Undo last dictation | `Ctrl+Alt+Z` | `undo` |
| Copy last dictation | unset by default | `copy_shortcut` |
| Murmur / AI Writer listening | `Ctrl+Alt+M` | `command` |

All shortcuts can be changed on the Shortcuts page or in `config.json`.

Push-to-talk works like this:

- Hold `Ctrl+Alt+D` for at least the hold threshold (250 ms by default, set by `hold_threshold_ms`). The island shows the live audio level while recording. Release the shortcut to stop and transcribe.
- **Tap records** (`tap_records`) is on by default: a short press starts recording at once, and the next press stops and transcribes.
- With **Tap records** off, a tap shorter than the threshold opens the Dictate options panel instead: **Start**, spoken language, tone, **Cleanup**, and **Press Enter twice**.
- The microphone records 16 kHz mono PCM. Dictation accepts recordings up to 1800 seconds at a time, and long audio can be processed in blocks (`chunk`, 6 seconds by default).
- `Esc` dismisses the island. The island **Undo** button calls the same undo path as `dictate undo` (or `Ctrl+Alt+Z`). Pressing Undo twice within 1.8 seconds undoes two recent dictations if both exist.

The text is delivered by the selected **Insert method** on the Dictation page:

- **Paste** (`paste`): fastest; pastes the text and restores the clipboard afterwards.
- **Type** (`type`): types the text; useful where paste is blocked.
- **Clipboard** (`clipboard`): copies the text so you can press `Ctrl+V` yourself.

Other output switches are **Trailing space** (`trailing_space`), **Press Enter when done** (`submit`), and **Type while speaking** (`live_type`). With live typing, the island updates the partial text at the cursor through `/live/captions` and `/insert` every 500 ms, then replaces the live text with the final sentence.

Language settings:

- `from` is the main language code, default `en`. The Dictation page calls it **Main language**, and the island language menu posts `{ "from": "<code>" }` to `/settings`. It is the fallback for cleanup and the usual writing language in AI Writer.
- **Detection is always on.** `/dictate` sends `auto` to the recogniser unless the request names an explicit `x-dictate-language` code. Whisper models detect the language from the audio. Parakeet v3 declares pt-PT, en, es, fr, de and it in its manifest, with pt-PT validated; it has no language selector. The old `auto_language` setting is ignored.
- Murmur reads the language from the transcript for the 26 languages it can tell apart and keeps every language it finds. A sentence that mixes languages, or switches mid-sentence, applies the spoken punctuation commands of each language and skips filler removal for ambiguous words such as `um` (article in Portuguese, filler in English). Recognition is limited to the languages the installed voice model supports. When `languages` is set, detection is limited to that list, with its first entry as the fallback.

### Hands-free dictation and the 1100 ms auto-commit

- Dictate’s own hands-free mode (`Ctrl+Alt+Shift+D`) toggles a recording: press once to start, press again to stop, transcribe and insert. It does not wait for silence by itself.
- The **1100 ms auto-commit** belongs to Murmur’s continuous microphone loop in `companion.js`. That loop keeps the microphone open, keeps about 350 ms of pre-roll audio, and commits an utterance automatically after **1100 ms of silence**. Longer pauses let a sentence finish instead of breaking into fragments.
- The continuous loop caps one utterance at **30 seconds while listening** and **20 seconds while a task is busy**. Voice activity below 90 ms is ignored, and transcripts made only of fillers or noise (`um`, `uh`, `hmm`, `erm`…) are discarded.
- In continuous mode, the final transcript is sent to `/dictate` with cleanup headers off (`x-dictate-clean: off`) and passed to the agent or AI Writer. Dictate’s normal cleanup pipeline is used by the island and hands-free Dictate path instead.

### Cleanup pipeline

A finished dictation passes through cleanup before it lands in the app:

1. The speech engine transcribes the audio. Selecting **Cleanup** off on the island sends `x-dictate-clean: off`, which forces the **Keep the words** strength for that request.
2. The route detects the transcript language or languages, then the speech sidecar applies cleanup strength for that language, vocabulary replacements and, when enabled, a model-backed smart rewrite.
3. The Rust route applies saved phrases, tone, local deterministic cleanup and an optional cleanup hook. The **Cleanup → Rules** switches control filler removal, punctuation/casing and technical-term preservation.

The deterministic cleanup rules on the **Cleanup → Rules** tab are:

| Setting | Config field | Default | Effect |
| --- | --- | --- | --- |
| Remove filler words | `remove_fillers` | on | Drops built-in hesitations (`uh`, `uhm`, `umm`, `erm`, `hmm`; plus `um` and `er` when the base language is English) and your extra filler list. |
| Fix punctuation & casing | `apply_corrections` | on | Fixes English stutters, lower-case “i” to “I”, repeated spaces, spaces before punctuation, sentence casing and final punctuation. |
| Preserve code & technical terms | `preserve_technical` | off | Leaves shouting/casing alone so identifiers, commands and file names stay intact. |
| Extra filler words | `fillers` | empty | Additional words or short phrases (up to 40 characters each) to drop. |

Two more deterministic helpers always run with punctuation repair: spoken ordinals become numbered lists (`first, buy milk, second, eggs` becomes `1. Buy milk\n2. Eggs`; Portuguese `primeiro`/`segundo` also works), and French keeps its space before `?`.

#### Tone rules

The tone picker is on the Cleanup → Rules live preview and in the island options. It is stored as `style` and posted to `/style`.

| Tone | Stored value | Text change |
| --- | --- | --- |
| As spoken | empty | No tone shaping. |
| Formal | `formal` | Capitalizes sentence starts and adds a final full stop. |
| Casual | `casual` | Lowercases the first character (except a starting “I”) and removes a final full stop. |
| Excited | `excited` | Replaces a final full stop with an exclamation mark. |

For a single dictation, the island also sends `x-dictate-style: formal|casual|excited`; this overrides the saved tone for that request. AI Writer also receives the saved tone as **Preferred tone for this app** in its prompt.

#### Smart rewrite

The **Cleanup → Smart rewrite** tab adds an optional model pass:

- **Mode**: `off`, `auto`, `local` (**On this computer**) or `cloud` (`intelligence.mode`).
- **Strength**: `original` (**Keep the words**), `light` (**Light touch**) or `intelligent` (**Rewrite fully**) (`intelligence.clean`).
- **Model** enables or disables the model pass (`intelligence.cleanup_llm`). **Cloud** allows cloud providers (`intelligence.allow_cloud`).
- Provider, model, base URL, local server URL, local model and prompt are stored in `intelligence.provider`, `intelligence.model`, `intelligence.base_url`, `intelligence.local_url`, `intelligence.local_model` and `intelligence.prompt`; the cleanup API key controls sit on the Cleanup page.
- A model edit is checked before it is kept: it must stay within length limits, keep every number, add no new names and contain no commentary. If the check or request fails, Murmur keeps the deterministic text and records the fallback reason.

A developer hook can also run on cleaned text. Set `DICTATE_CLEAN_HOOK` to a stdin/stdout command, or place an executable script at `<data folder>/hooks/transcription`. The hook has a 30-second timeout and falls back to the previous text if it fails or returns nothing.

### Snippets (Saved phrases)

Saved phrases replace a cue with full text after transcription, before tone and cleanup.

- Open **Cleanup → Words → Saved phrases**, enter a cue such as `my address`, enter the text to type, then press **Add** and **Save phrases**.
- The Cleanup page keeps up to 200 saved phrases. There, a cue is at most 60 characters and its text is 1–2000 characters. The `dictate snippet add` command accepts cues up to 120 characters and text up to 2000 characters.
- Matching is case-insensitive and word-based. Cues are tried longest first, and punctuation at the edge of words is ignored. A dictation that is only the cue (“My address.”) becomes the full saved text.
- Terminal equivalent:

```powershell
dictate snippet add "my address" "12 Example Street, Lisbon"
dictate snippet list
dictate snippet remove "my address"
```

Saved phrases are stored in `snippets` inside `config.json`. They do not expand `{{date}}`, `{{time}}` or `{{name}}` placeholders; those placeholders belong to Vocabulary short phrases below.

### Vocabulary

**Cleanup → Words → Vocabulary** stores names and terms the way you want them written. It has three groups:

- **Terms**: for example, heard as `jason`, written as `JSON`.
- **Abbreviations**: for example, heard as `a p i`, written as `API`.
- **Short phrases**: for example, heard as `on my way`, written as `On my way, be there in five.`

Vocabulary lives in `vocabulary.json` in the Murmur data folder. Replacements are case-insensitive whole-word matches and keep the casing style of the spoken text. Short phrases also expand placeholders: `{{date}}` (for example `20 December 2026`), `{{time}}` (24-hour time) and `{{name}}` (the `name` value in `config.json`). Vocabulary is applied by the cleanup engine after deterministic cleanup. AI Writer also receives up to 16 terms and 8 vocabulary or saved phrases as preferred spellings and phrases in its prompt.

### Dictation undo and history

- `dictate undo`, `Ctrl+Alt+Z`, the island **Undo** button, and `POST /undo` remove what the last dictation wrote. They do not undo files changed by Murmur; file undo is on the AI Writer page and is described in Mode 3.
- Finished dictations are stored in the local history (`history_days` and `history_keep` control retention; `0` keeps all within the other limit). History is local to the Murmur data folder.

## 3. Mode 2: AI Writer (Writing at the Cursor)

### Requirements and start

1. Open **AI Writer** and turn on **Turn AI Writer & Murmur on** (`writer`).
2. Configure a provider under **Engine & connection** (see section 6) and pick or install a model. The status banner shows **AI Writer is ready** when the provider is usable.
3. Turn on **Show me the draft before it lands** (`writer_review`) if you want to approve every text draft in the companion card before insertion.
4. Keep **Let Murmur click and type in your apps** (`writer_actions`) off for pure writing; turn it on only when you also want desktop control and annotations.
5. Press `Ctrl+Alt+M` in any app to start Murmur listening, then say your writing request and pause. You can also test requests on the AI Writer page under **Try it**, with **Insert at cursor** and **Copy**.

The AI Writer context includes the active app name, selected text (up to 1800 characters), clipboard text (up to 800 characters when different from the selection), the last three dictations, preferred terms and phrases, the active window’s accessibility summary (when app actions are on), your saved instructions, preferred tone, the request language, every language mixed into the request, the usual writing language, and saved task memory when resuming a task.

### How a text result lands

- Only writing requests are inserted at the cursor. `writes_at_cursor` keeps questions, commands and screen-note requests out of automatic insertion.
- If **Show me the draft before it lands** is on, or if the focused window changed while the model was writing, the draft stays in the companion card and asks **“Insert this draft at the cursor?”**. Press **Confirm** to insert it or **Decline** to keep it out of the app.
- If the window is still focused and review is off, the result is delivered to the original field using the dictation delivery mode (`paste`, `type` or `clipboard`).
- If the request needs clicks, typing into another app, files, notes on screen or commands, Murmur routes it to the Desktop Co-Pilot instead and does not insert it as plain text. For example, “Write on screen: buy milk” is a screen note, not cursor text.
- The response follows the language of the request. If the request mixes languages or switches mid-sentence, each part keeps the language it was spoken or written in; Murmur never translates, merges or flattens the languages. A translation request uses the language named in the request; when no language is named, it falls back to the main language (or English when no main language is set).

### Task modes in AI Writer

Murmur recognises these task intents from cues in many languages: **Translate**, **Shorten**, **Summarize**, **Formal**, **Casual**, **Expand**, **Reply**, **Email**, **List**, **Fix**, **Continue**, **Ideas** and **Rewrite**. Requests without a cue are free-form and still follow the general instruction to do exactly what was asked.

| Example request | Task | Result |
| --- | --- | --- |
| “Write a short poem about the sea.” | Free-form | A short poem, inserted at the cursor. |
| “Reply to this email.” | Reply | A reply in the message’s language and register, using the selected or visible message. |
| “Rewrite this in a formal tone.” | Formal | A formal rewrite that keeps every fact, name, number and the language. |
| “Make it shorter.” | Shorten | A shorter version that keeps every fact, name, number and the language. |
| “Translate this to English.” | Translate | Only the translation, in the language named in the request. |
| “Translate this into French.” | Translate | Only the French translation. |
| “Summarize this in three points.” | Summarize | A short summary in the language of the content, with no invented facts. |
| “Draft a letter to the landlord.” | Email | An email or letter in the language of the request with greeting, short body and sign-off. |
| “List the steps.” | List | A clear list with one item per line, keeping every fact, name and number. |
| “Proofread this paragraph.” | Fix | Spelling, grammar and punctuation only; the person’s words, order and tone stay. |
| “Continue the text.” | Continue | Continues from where the text stops, matching tone, language and subject without repeating. |
| “Brainstorm names for a cafe.” | Ideas | Short, practical ideas in the language of the request. |

## 4. Mode 3: Murmur Desktop Co-Pilot

### Start and safety switches

- Press `Ctrl+Alt+M` (or use **Open Murmur** on Home / **Show Dot** on the Murmur Co-Pilot page). The companion dot shows **Listening**, **Generating**, **Acting** and **Needs a look**.
- Turn on **Let Murmur click and type in your apps** (`writer_actions`) to let Murmur read the accessibility tree, annotate controls, click, type, open apps and files, and run commands. Without it, acting tools (click, type, key, scroll, annotate, open/close windows, files and commands) fail with the screen-actions-off message. That message calls the switch “Let Murmur act in the app window”; the switch label on the AI Writer page is **Let Murmur click and type in your apps**.
- Turn on **Remember notes** (`manage_memory`) to keep notes between requests.
- Say **“stop listening”**, **“stop murmur”**, **“desliga o murmur”**, **“desliga murmur”** or **“desliga a escuta”** to close the companion session. You can also double-click the dot or press `Esc` twice to dismiss Murmur, the island and overlay. A single `Esc` closes the companion card when it is open.
- A task finishes or stops and returns control instead of leaving the coordinator busy.

Murmur calls one JSON tool per step (or a short array/batch). The tool result goes back to the model, the screen block is refreshed, and Murmur continues until it can answer in one short sentence. Limits per request are **28 steps**, **24 mutating actions** (click, type, key, click-at, drag, close window, write file, command), **20 navigation actions** (scroll, open, focus window) and **60 seconds** of waits. A batch accepts at most **16** quick actions, and one model step can contain at most **4** calls.

### Screen Annotations

Annotations appear in a separate overlay window. It is click-through, never takes keyboard focus and never blocks your work.

| Voice example | Tool | What it does |
| --- | --- | --- |
| “Circle the Save button.” | `annotate` with `name`/`id` and `shape: "circle"` | Locates the control in the front window and draws a circle around it. |
| “Highlight the search box.” | `annotate` with `label` | Marks the named control or rectangle. The default shape is a box; `shape: "circle"` draws a circle. |
| “Point to the Send button.” | `annotate` | Highlights the control with a short label. The prompt routes “circle”, “highlight” and “point to” to `annotate`. |
| “Write on screen: the meeting starts at ten.” | `screen_note` | Shows a floating, click-through note with that title or lines. |
| “Put a note on screen: buy milk.” | `screen_note` | Same note overlay. With `persist: true` it stays up to 30 minutes. |
| “Show me a list of recent dictations.” | `screen_note` (after reading the list) | Shows the list as a click-through note. |
| “Clear annotations.” / “Clear.” / “Hide.” | `clear_annotations` or voice reflex | Clears circles, highlights and notes. |

Notes on annotation limits:

- `annotate` takes a control `name` or `id` (for example `#1`), or a rectangle with `x`, `y`, `width` and `height`. Width and height must be 1–10,000 pixels. Labels are shortened to six words and 48 characters.
- `screen_note` needs a `title` or at least one line. The title is up to 80 characters; it accepts up to 12 lines of 220 characters each. Without `persist`, a note fades after `annotation_seconds` (default 8 seconds, selectable as 4, 8, 15 or 30 on the AI Writer page and clamped to 2–60 seconds). With `persist: true`, the default is 900 seconds and the maximum is 1800 seconds.
- Opening an app, switching windows or scrolling clears annotations automatically, as do the clear commands and `clear_annotations`.
- `annotate` requires the app actions switch and a front window with readable controls. `screen_note` does not require the app actions switch.

### Desktop & Browser Control

Browser content uses the same Windows accessibility tree as desktop apps. Murmur does not install a browser extension or inject page scripts. It reads controls, windows and web content through UI Automation, clicks them, types into focused fields and reads pages with vision or OCR when needed.

| Tool | Arguments | Behavior and limits | Voice example |
| --- | --- | --- | --- |
| `open` | `app`, `url`, `folder` or `query` | Opens an app, web address or folder, or searches the web through a browser. If the target was not clearly named in the request, Murmur asks for confirmation first. | “Open Notepad.” / “Open the Downloads folder.” / “Open https://example.com.” |
| `focus_window` | `name` | Switches to a matching open window and reads its controls. | “Switch to Excel.” |
| `close_window` | `name` (optional) | Closes the named window, or the front window when no name is given. It asks for confirmation unless your request names the window to close. | “Close Notepad.” |
| `list_windows` | none | Lists open windows (up to 12 shown). | “List the open windows.” |
| `read_screen` | none | Reads the accessibility tree of the front window: title, focused control, text, scroll position and numbered controls like `#1 btn "Save"` or `#2 inp "Subject" val="Hi"`. | “Read this window.” |
| `click_control` | `name` or `id` | Presses a button, link, tab or menu item by name or `#number`. Destructive names (Send, Submit, Delete, Pay, Buy, Close, Confirm, etc.) ask for confirmation first. | “Click Save.” / “Click Delete.” (asks first) |
| `type_text` | `text` | Types up to 20 lines and 4,000 characters into the focused editable field. It refuses password fields and non-text focus. | “Type the meeting notes.” |
| `press_key` | `keys` | Presses any named key or combination with ctrl, alt, shift or win, such as Tab, arrows, Page Up, Page Down, Home, End, Backspace, Enter, Delete, Escape, F1-F12, letters and numbers, or ctrl+a and alt+tab. Unknown keys are refused with the supported list. | “Press Tab.” |
| `click_at` | `x`, `y`, `button` (`left`/`right`), `count` (`1`/`2`) | Clicks a screen pixel point. It asks for confirmation unless the request explicitly asks to click there. | “Double-click at 500, 320.” |
| `drag` | `x1`, `y1`, `x2`, `y2` | Drags between two screen points. It asks for confirmation unless the request explicitly asks for a drag. | “Drag from 200, 300 to 600, 300.” |
| `scroll` | `direction` (`up`/`down`/`left`/`right`), `amount` 1–10 (default 3) | Scrolls the front window; amounts of 5 or more scroll one large page. | “Scroll down the page to the pricing section.” |
| `batch` | `actions` array | Runs up to 16 quick actions in order: `click_control`, `type_text`, `press_key`, `click_at`, `drag`, `scroll`, `wait`, `focus_window`. It stops on a stop signal, an action failure, or an unexpected foreground window change. Nested batches are rejected. | “In the form, click Name, type Ana, click Email, type ana@example.com, and click Save.” |
| `wait` | `seconds` 0.5–5 | Waits briefly, waking every 50 ms to check for a stop. | “Wait a moment.” |
| `plan` | `steps` | Stores a short plan of up to 8 steps in task memory. | “Plan the steps first.” |

#### Screen inspection: `inspect_screen`, the silent router, OCR and screen vision

Use `inspect_screen(question, region?, seconds_ago?)` when the accessibility tree is not enough: images, icons, charts, dialogs rendered on screen, or “where is…” questions.

- `region` (optional, string `"x,y,width,height"` in screen pixels) limits the answer to one screen rectangle. `seconds_ago` (optional, 0 to 30) looks at a recent frame from the screen ring instead of the live screen. If the ring has no frame old enough, Murmur says so instead of guessing; it never takes a fresh GDI screenshot for a past time.
- **Screen memory is on by default.** Turn off **Keep a short screen memory** in AI Writer settings (`screen_memory` in the config) to capture the screen only when you ask a screen question. While it is on, Murmur keeps the last 30 frames of the front window in memory only; nothing is written to disk.
- **Silent router**: the question decides the cheapest path. Control and location questions (“where is the Save button”, “what should I click”) use the accessibility tree from a 4-second cache (no screenshot). Text questions (“read the screen”, “what does the error say”) use Windows OCR on the changed part of the screen. Image, video, colour and picture questions use the screen vision model. One screenshot is reused from the ring buffer when the last frame is under 10 seconds old; GDI capture is only a fallback.
- **Screen vision model on port `8178`**: loaded only when needed, from the AI Writer page (**Screen vision → See the screen in more detail — install**). It stays in memory while in use and unloads after 120 seconds idle, or at once when Murmur is busy with a task; the writer model on `8177` is not touched. Profiles pick themselves from RAM (`GlobalMemoryStatusEx`): under 8 GB uses UIA and OCR only; 8–16 GB recommends SmolVLM2 2.2B; 16 GB or more recommends Qwen2.5-VL 3B (Moondream 2 is also listed). The JSON state is at `GET /eyes/vision`; a download starts with `POST /eyes/vision/install` (body `{"id":"qwen25vl3b"}` is optional; 202 on start, 409 when a download is already running or RAM is under 8 GB).
- **Set-of-Mark overlay**: before a vision request, Murmur draws high-contrast numbered markers (`[1]`, `[2]`, ...) on candidate regions found by UIA and Windows OCR. The markers exist only in the private image sent to the model; the user’s screen is not changed. The prompt lists each mark with its centre, and the model can answer with `click_mark(id=N)`. `click_mark(id)` clicks the centre of mark N from the latest `inspect_screen` for the same window (marks expire after 5 minutes).
- **BYOM multimodal**: when no local vision model is installed and the active provider supports vision, Murmur sends the screenshot to that provider with the question. The prompt asks for the target description and its centre in screen `(x, y)` pixels, in the language of the question.
- **Text only**: with no vision model and no vision provider (or `writer_vision` set to `off`), Windows OCR returns lines like `#ocr1 "Play" @(420, 680) rect x,y,w,h`, followed by an instruction to use `click_at(x,y)` or `annotate` with the rectangle. OCR reads text only; it cannot see pictures or colours. Murmur says so plainly instead of pretending to see.
- If a vision request fails, Murmur falls back to OCR and prefixes the answer with the vision error.
- Example: “Where is the Save button?” returns the control location or OCR coordinates; “What does this dialog say?” returns the visible text. Answers appear in the companion card and are not typed at the cursor.

#### Reliability and precision guards

- **Adaptive typing** (`insert.rs`): short single-line text uses direct `SendInput` (also for fast streaming chunks). Text with multiple paragraphs, emoji variation selectors or non-BMP characters uses atomic clipboard insertion with the previous clipboard restored after 80 ms. If direct typing fails, Murmur retries through the clipboard path.
- **Anchor-based recipes** (`skills.rs`, `screen.rs`): learned `click_at` and `drag` actions store the nearest visible UIA control name with the offset from its centre, in addition to window fractions. Replay uses the anchor when that control still exists and falls back to the fractions otherwise.
- **Modifier guard** (`input_watch.rs`): isolated `Ctrl`, `Shift`, `Alt`, `Win` keys and the default Murmur Ctrl+Alt shortcuts (D, M, U) do not pause an acting task. Custom shortcut combinations are not checked yet. Real typing/navigation keys and mouse movement still pause it.
- **Live status**: the companion polls `/agent/state` every 25 ms while working and shows `Listening`, `Thinking`, `Acting: <current step>` and `Done`. The step label comes from `Hooks::step` in the coordinator.
- **Adaptive wait** (`eyes`, `writer/tools.rs`): link/navigation clicks and `open` wait until screen changes and UIA events are quiet for 250 ms, with a 2.5 s safety ceiling, instead of a fixed sleep.
- **Actionability guard** (`screen.rs`): `click_control` and `type_text` refuse disabled or offscreen controls before clicking, and report the exact reason (for example `Button "Save" is currently disabled.`). Silent UIA actions keep the same check.
- **Transient retry** (`writer/http.rs`, `writer/provider.rs`): external providers retry once with 300–600 ms jitter on HTTP 429/503 or network/timeout errors before any token is emitted, while respecting Stop/Pause. If an external provider cannot be reached and a local writer is installed, Murmur falls back to the local model.

#### Proactive tips on screen

Murmur can show a short help note when the accessibility policy notices a window showing an error dialog or a window that came back after being closed (`eyes/policy.rs`). Tips follow strict silence rules: never while you are typing or moving the mouse, never while the coordinator is busy, a cooldown between tips, a soft fade-out, and a tip disappears as soon as you click or press a key. Turn them off with **Show tips** (`show_tips` in the config, default on). The app listens on `GET /eyes/events` (token required, Server-Sent Events with `{"observation":{"kind","window","message"}}`); `GET /eyes` shows whether screen memory is enabled, the current ring state and last tip. The note appears in the island/`screen_note` overlay as a non-persistent tip.

#### Files with undo

All file tools work on the local computer and are available when app actions are on.

| Tool | Behavior | Voice example |
| --- | --- | --- |
| `list_folder` | Lists a folder, up to 40 entries. Omit `path` for the home folder. Home aliases such as `desktop`, `documents`, `downloads`, `pictures`, `music` and `videos` resolve to the user’s folders. | “List the files in Downloads.” |
| `search_files` | Searches file names and text. It skips noise folders, looks up to 6 folders deep and stops after 15 matches or about 1.5 seconds. Query text is limited to 100 characters. | “Find files with budget in Documents.” |
| `read_file` | Reads a text file, up to 64 KiB from disk, and returns up to 1,200 characters to the model. | “Read notes.txt from Documents.” |
| `write_file` | Writes or appends text, up to 50,000 characters. If you did not name the file or its path in the request, Murmur asks for confirmation first. | “Write these notes to meeting-notes.txt in Documents.” |

File writes are backed up so they can be undone:

- Before overwriting or appending to an existing file of up to 20 MiB, Murmur copies the old file to its backup folder. New files are tracked too.
- The last **10** file changes are kept in `file_undo.json`.
- To undo, open **AI Writer → Computer activity** and press **Undo last file change** (or call `POST /activity/undo`). This restores an overwritten or appended file, or removes a file that was newly created. If the old file was larger than 20 MiB, no backup was kept and the undo is refused with an explanation.
- File undo is separate from `dictate undo` / `Ctrl+Alt+Z`, which only undoes the last dictation insertion.

#### PowerShell: `run_command`

`run_command(command, timeout?)` runs one Windows PowerShell command.

- It runs `powershell.exe -NoProfile -NonInteractive -Command` from your home folder with UTF-8 output, then returns `Exit code N.` plus stdout/stderr, clipped to 1,400 characters.
- The command must be one line and at most 1,000 characters. The timeout defaults to 15 seconds and is clamped to 1–20 seconds. When time runs out or you stop the task, Murmur kills the process tree.
- Murmur asks for confirmation unless the command was explicitly named in your request. Destructive commands always wait for confirmation, even if named: for example `Remove-Item`, `rm`, `del`, `Set-Content`, `Out-File`, `Add-Content`, `taskkill`, `Stop-Process`, `shutdown`, `reg`, `sc`, `schtasks`, `netsh`, `Invoke-Expression`/`iex`, nested shells and any command containing `>` redirection. The full list is in `crates/dictate-cli/src/pc.rs`.
- Example: “Run Get-Date in PowerShell.” names the command, so it can run directly. A request such as “Run a PowerShell command that lists the files here.” does not name the command; Murmur pauses the task and asks you to confirm or decline before running `Get-ChildItem`.

#### Web research: `web_search` and `read_url`

- `web_search(query, limit?)` searches DuckDuckGo’s HTML/Lite endpoints. `limit` defaults to 5 and is clamped to 1–8 results. Each result includes title, URL and snippet.
- `read_url(url, query?)` fetches a public web page (body limit 2 MiB) and extracts clean text, up to 8,000 characters. When `query` is given, the result includes a focused excerpt around the query.
- The prompt tells the model to search first, read the useful pages, and cite links in the answer; it opens a browser only when asked. These tools make network requests only when the model calls them for your request.
- Example: “Search the web for the latest Node.js LTS release and give me the link.” Follow with “Read the second result.” if needed.

#### Notes, clipboard, history and reminders

| Tool | Limits | Example |
| --- | --- | --- |
| `save_note` | Text up to 4,000 characters; stored locally. | “Save a note: call the supplier tomorrow.” |
| `copy` | Text up to 20,000 characters; kept on the clipboard. | “Copy this paragraph.” |
| `search_dictations` | Query clipped to 200 characters; returns matching history entries. | “Find my dictation about the budget.” |
| `recent_dictations` | `limit` 1–10, default 5. | “Show my last three dictations.” |
| `remind` | `seconds` or `minutes` plus `text`; delay from 5 seconds to 24 hours, text up to 200 characters, up to 50 pending reminders. | “Remind me in 20 minutes to call Ana.” |

Reminders are listed on the AI Writer page and can be cancelled there. Notes and history are local; `manage_memory` controls keeping notes between requests.

### Instant Interruption and Resume with New Rules

Murmur watches your input and the task while it works. You can take control at any moment, by mouse, keyboard or voice.

#### Touching the mouse or keyboard

- Low-level Windows hooks in `input_watch.rs` ignore input that Murmur injects itself, so Murmur does not pause because of its own clicks or typing. Tiny mouse jitter (under 6 pixels), a single wheel notch and input inside Murmur’s own windows are ignored. There is a 90 ms grace period after injected input.
- While Murmur is **Acting**, a human click outside Murmur’s windows, a key press, a right/middle click or a significant scroll (two wheel notches) pauses the task through `/agent/pause`. A click on a highlighted annotation also records “Person clicked the highlighted target” in task memory.
- The coordinator also runs a watcher every 450 ms. It checks whether the target window is still open, the foreground window, and the last user input tick. A change cuts the current turn. Mouse movement changes that input tick, so moving the mouse can cut a generating turn even without a click. After an action, the watcher holds still and then suppresses its own screen changes for 30 seconds so Murmur’s own actions do not look like user input.
- When a turn is cut, the coordinator waits up to **700 ms** for a voice reflex or new rule to arrive, then pauses the task and saves a checkpoint. If the window changed, the checkpoint says **“The window changed. Check it before continuing.”** Otherwise the task is paused with its current state.
- On pause, the companion dot shows **Needs a look** and says **“Paused. Say continue or give a new rule.”** Press **Continue** or say **“Continue”** / **“Resume”** to pick the task back up.

#### Speaking during a task

While a task is running or paused, the companion keeps listening with voice activity detection and sends recognized speech to `/reflex`:

1. First it tries `commit: false`, which only returns an instant reflex (`pause`, `stop`, `resume`, `clear_annotations`, a key or `none`).
2. If the phrase is not a reflex, it must last at least 450 ms and contain at least two words (or start with `rule`, `regra` or `lembra`). Murmur then commits it with `commit: true`.
3. With an active task, a non-reflex phrase becomes a **session rule**. The coordinator adds the rule, saves a checkpoint **“Paused for a new rule.”**, pauses the running task and resumes it. The old task goal, steps, rules, checkpoint, done steps and action log stay in task memory.
4. The next turn uses `collect_resume`: it finds the current foreground window and app, reloads the task memory, and refreshes the screen context while keeping the session rules.

Typing alone does not change the screen fingerprint, and Murmur’s own companion window is ignored, so the task stays running while you speak or the companion updates.

Examples:

- While Murmur is working, say **“Wait”** or **“Pause”**. The task pauses; say **“Continue”** or **“Resume”** to continue.
- Say **“Use gray instead of blue.”** during the task. It is not a reflex, so it is saved as a rule; the task resumes with that rule in memory.
- Say **“Stop using blue, use gray instead and continue.”** This is a compound sentence, not a reflex. It becomes a rule and the task resumes automatically.
- Say **“Stop”** or **“Halt”** to stop the task. The task status becomes stopped, which clears the busy coordinator; the next request starts fresh.
- Press **Confirm** or **Decline** on the companion card when a destructive action, file write, command or unnamed window close asks for approval. Confirm runs the pending action and completes the task; Decline records the refusal and stops the task. A task waiting for confirmation is paused with the checkpoint **“Waiting for confirmation.”**

When you start a new request while a task is paused, the coordinator also recognizes resume phrases: `continue`, `continua`, `continuar`, `continues`, `resume`, `resumes`, `go on`, `keep going`, `carry on`, `segue`, `prossiga`, `pode continuar`, `finish`, `termina` and `acaba`. If the request contains both a rule and a resume phrase, `rule_from_request` removes continuation tails (such as “and continue”, “and resume”, “e continua”, “segue”) and leading fillers (`ok`, `okay`, `please`, `por favor`, `agora`) before saving the rule.

## 5. Instant Voice Reflexes (< 150 ms)

Reflexes are local string checks. They do not call a model, which keeps the local path fast. The API measures the `/reflex` latency and reports the last 500 samples at `GET /reflex/stats` as `samples`, `p50_ms`, `p95_ms` and `last_ms`; use that endpoint to confirm the under-150 ms target on your computer.

### Complete reflex table

| Reflex action | English commands | Portuguese commands |
| --- | --- | --- |
| Pause | `pause`, `wait` | `para`, `pausa` |
| Stop | `stop`, `halt` | — (Portuguese `para` maps to Pause) |
| Resume | `continue`, `resume`, `go on`, `keep going` | `continua`, `segue` |
| Clear annotations and overlay | `clear`, `clear screen`, `clear the screen`, `clear annotations`, `clear overlay`, `hide`, `hide annotations` | `limpa`, `apaga anotações` |
| Key: Left | `left` | `esquerda` |
| Key: Right | `right` | `direita` |
| Key: Up | `up` | `cima`, `sobe` |
| Key: Down | `down` | `baixo`, `desce` |
| Key: Page Up | `scroll up`, `page up` | — |
| Key: Page Down | `scroll down`, `page down` | — |
| Key: Backspace | `backspace` | `apaga` |
| Key: Delete | `delete` | — |
| Key: Enter | `enter` | `enter` |
| Key: Escape | `escape`, `esc` | `esc` |

### How the router separates reflexes from compound phrases

`reflex::normalise` prepares the text before `classify` compares it with the table:

1. Trim surrounding whitespace and punctuation (`. , ! ? ; : - — –`).
2. Lowercase all characters.
3. Fold accents to plain letters (`á à â ã ä` → `a`, `é è ê ë` → `e`, `í ì î ï` → `i`, `ó ò ô õ ö` → `o`, `ú ù û ü` → `u`, `ç` → `c`, `ñ` → `n`).
4. Collapse whitespace to single spaces.

`classify` then requires an **exact full-string match**. It never searches for a command inside a longer sentence. Anything extra produces `None`:

- “stop using blue, use gray instead and continue” → not a reflex.
- “clear the notes and write a summary” → not a reflex.
- “keep going and open the file” → not a reflex.
- “scroll down and read the next item” → not a reflex.
- “clear the background and use grey” → not a reflex.
- “apaga tudo” → not a reflex.

What happens to `None` depends on where the phrase arrived:

- **While a companion task is running or paused**: the companion only commits phrases that meet the voice-duration and word rules. A committed non-reflex phrase goes to `/reflex` with `commit: true`, becomes a session rule, and resumes the task (see Mode 3). With `commit: false`, `/reflex` returns `{"ok":true,"action":"none"}` for non-reflex text.
- **While the companion is idle**: speech goes to `/write` as an AI Writer request, not to the reflex router.
- **When a reflex matches**:
  - `pause` (and Portuguese `para`/`pausa`) pauses the active task and keeps its memory. Without an active task, `/agent/pause` is harmless.
  - `stop`/`halt` stops the task and hides the pointer.
  - `clear` / `hide` clears the overlay through `clear_annotations`.
  - `resume` resumes a paused active task. If there is no paused active task, `/reflex` returns `409 Conflict` with `{"ok":false,"error":"there is no paused task to resume"}`.
  - Key reflexes need a front window or the captured target window; otherwise they return `409 Conflict` with “There is no window in front to send the key to.” Enter uses the Enter key path; Delete, Page Up and Page Down send their Windows virtual keys (`0x2E`, `0x21`, `0x22`).
- A non-reflex `/reflex` call with `commit: true` returns `409 Conflict` when there is no active task: “there is no task yet” when no task exists, or “there is no active task for that rule” after a finished or stopped task. An empty text returns `400 Bad Request`; missing or wrong API token returns `401 Unauthorized`.

## 6. BYOM Setup Guide (Bring Your Own Model)

Bring your own model (BYOM) means every AI Writer and Murmur request uses the same provider contract, `AgentProvider`, whether the model is a local GGUF served by `llama-server`, a local OpenAI-compatible server, a cloud API or an external CLI agent.

### Where to configure it

Use **AI Writer → Engine & connection → Provider** in the app:

1. Pick a **Provider**.
2. Fill the fields that the provider needs: **Server address**, **Model**, **API key**, **CLI command**, **Context window** and **Vision**.
3. Press **Save engine**, then **Start AI Writer** / **Check again**.

The equivalent fields in `%APPDATA%\murmur\config.json` (or the file named by `DICTATE_CONFIG`) are:

| Field | Meaning |
| --- | --- |
| `writer` | Turns AI Writer and Murmur on. |
| `writer_actions` | Allows clicking, typing, screen reading, annotations, files and commands. |
| `writer_review` | Shows text drafts in the companion card and waits for **Confirm** before inserting. |
| `writer_provider` | Provider name. Empty means `local`. |
| `writer_base_url` | Optional server address; empty uses the provider default. Must start with `https://`, or `http://` only for a server on this computer (loopback). |
| `writer_model` | Model name for API, server and custom providers. |
| `writer_api_key` | API key typed in the app; kept per provider in Windows Credential Manager and removed from `config.json` when stored. |
| `writer_command` | CLI command for `cli` (for example `claude` or a full quoted path). |
| `writer_vision` | `auto`, `on` or `off`. Auto guesses support from the provider and model; On sends screenshots; Off uses Windows OCR. |
| `writer_context_window` | `0` picks 4096 tokens for local models or 8192 for external providers. A value from 4096 to 1,000,000 overrides it. |
| `writer_instructions` | Short rules added to every writer and Murmur request, up to 2000 characters. Empty adds nothing. |
| `guide_mode` | Points at the control with a highlight without clicking, typing, opening or running anything. |
| `skydive_mode` | Frontier mode: uses the chosen non-local provider for planning and screen questions. Needs a cloud provider; local mode is the default. |
| `show_tips` | Shows short proactive help notes on screen (default `true`). Off keeps the screen quiet. |
| `cursor_speed` | `deliberate` glides the pointer to each click in about 350 ms; `normal` glides in about 190 ms with ease-out; `fast` moves it in about 80 ms. The glide stops at once if you move the pointer yourself. |

Each provider name in `PROVIDERS` is valid: `local`, `openai`, `openrouter`, `groq`, `together`, `deepseek`, `mistral`, `xai`, `moonshot`, `cerebras`, `fireworks`, `anthropic`, `gemini`, `ollama`, `lmstudio`, `localai`, `custom` and `cli`.

API keys entered in the app are stored per provider in Windows Credential Manager. The config file keeps the key field empty. Prefer the AI Writer page for keys; if you edit `config.json`, close Murmur first and do not share the file or paste real keys into issues or commits.

### Local models

#### Built-in `llama-server` with GGUF models

The `local` provider uses the app-managed `llama-server` runtime on `127.0.0.1:8177` and a catalogue of 12 GGUF models:

- Qwen3 4B (the default `writer` model), Qwen3 0.6B, Qwen3 1.7B, Qwen3 8B
- Gemma 3 1B, Gemma 3 4B, Gemma 4 E4B
- Llama 3.2 1B, Llama 3.2 3B, Llama 3.1 8B
- Mistral 7B Instruct, Phi-4 mini

Setup on the AI Writer page:

1. Set **Provider** to **Local llama-server** (`local`).
2. In the **Model** list, press **Install** for a model. Murmur downloads the pinned GGUF and the pinned `llama-server` runtime, verifies SHA-256 checksums and starts the server on loopback.
3. Press **Start AI Writer** (or **Check again**). The server is started with `-m <model> -c <context> -ngl <layers> --host 127.0.0.1 --port 8177`; `auto` GPU layers is the default. `DICTATE_WRITER_GPU` can set `auto`, `0` for CPU or a layer count. `writer_device` selects a named graphics card from the app.
4. An idle local server unloads after 600 seconds. Vision models also use their projector (`--mmproj`) when `writer_vision` is `auto` or `on`.

#### Screen vision slot (`8178`)

Murmur can run a second, separate `llama-server` for screen vision on `127.0.0.1:8178`. It is independent of the writer on `8177`, loads only when an image or video question needs it, and unloads after 120 seconds idle or when the coordinator is busy. The model files are official `ggml-org` GGUFs with pinned SHA-256 hashes, stored beside the writer models:

| Profile | RAM | Model file + projector | Licence |
| --- | --- | --- | --- |
| `qwen25vl3b` (recommended on this machine) | 16 GB or more | Qwen2.5-VL-3B-Instruct Q4_K_M + mmproj Q8_0 (2.8 GB) | Apache-2.0 |
| `smolvlm2` | 8–16 GB | SmolVLM2-2.2B-Instruct Q4_K_M + mmproj Q8_0 (1.7 GB) | Apache-2.0 |
| `moondream2` | optional, 16 GB or more | Moondream 2 text f16 + mmproj f16 (3.7 GB) | Apache-2.0 |

Under 8 GB of RAM Murmur offers no vision profile: it uses the accessibility tree and Windows OCR only. Install from the AI Writer page or with `POST /eyes/vision/install`.

Minimal config for the built-in local provider (install the models in the app; config alone does not download them):

```json
{
  "writer": true,
  "writer_provider": "local",
  "writer_actions": true,
  "writer_review": false,
  "writer_context_window": 0,
  "writer_vision": "auto"
}
```

#### Your own GGUF with `llama-server`

The built-in `local` provider only runs the app-owned catalogue. To use your own GGUF file, start `llama-server` yourself and connect Murmur as to an OpenAI-compatible server:

```powershell
llama-server -m C:\models\my-model.gguf --host 127.0.0.1 --port 8080 -c 8192
```

1. Confirm the server answers, for example at `http://127.0.0.1:8080/v1/models`.
2. In **AI Writer → Engine & connection**, pick **OpenAI-compatible** (`custom`).
3. Set **Server address** to `http://127.0.0.1:8080/v1` and **Model** to the model name shown by the server (or the alias you started it with). **Server address** is required for `custom`. Leave **API key** empty for a loopback server.
4. Press **Save engine**.

Minimal config:

```json
{
  "writer": true,
  "writer_provider": "custom",
  "writer_base_url": "http://127.0.0.1:8080/v1",
  "writer_model": "my-model"
}
```

Keep `llama-server` on loopback (`127.0.0.1` or `localhost`) so requests never leave this computer.

#### Ollama

```powershell
ollama serve
ollama pull qwen2.5:7b
```

1. On **AI Writer → Engine & connection**, press **Search again** under **AI on this computer**. Murmur probes Ollama at `http://127.0.0.1:11434`.
2. Press **Use qwen2.5:7b** (or your pulled model) in the discovered list. Murmur saves `writer: true`, `writer_provider: "ollama"` and the model name.
3. Or select **Provider → Ollama**, enter **Model** `qwen2.5:7b`, leave **Server address** blank to use the default `http://127.0.0.1:11434/v1`, leave **API key** blank, and press **Save engine**.

Minimal config:

```json
{
  "writer": true,
  "writer_provider": "ollama",
  "writer_base_url": "",
  "writer_model": "qwen2.5:7b",
  "writer_context_window": 0
}
```

#### LM Studio

1. Start the LM Studio local server (default port 1234) and load a model.
2. On **AI Writer → Engine & connection**, press **Search again**. Murmur probes `http://127.0.0.1:1234`.
3. Press **Use <model>** in the discovered LM Studio list, or select **Provider → LM Studio**, enter the exact model name that LM Studio shows, leave **Server address** blank for `http://127.0.0.1:1234/v1`, leave **API key** blank and press **Save engine**.

Minimal config:

```json
{
  "writer": true,
  "writer_provider": "lmstudio",
  "writer_base_url": "",
  "writer_model": "your-loaded-model",
  "writer_context_window": 0
}
```

LocalAI is also built in as provider `localai` with default `http://127.0.0.1:8080/v1`. Any other OpenAI-compatible server can use provider `custom` with its server address.

### Cloud APIs

Cloud providers are opt-in: a request goes to a cloud provider only when you configure that provider and use it. The context described in Mode 2 (selection, clipboard, window summary and task context as applicable) is sent to the provider you chose.

| Provider (UI label) | Config `writer_provider` | Default server address | Example models from the built-in list |
| --- | --- | --- | --- |
| OpenAI | `openai` | `https://api.openai.com/v1` | `gpt-4o-mini`, `gpt-4o`, `gpt-4.1-mini`, `o4-mini` |
| Anthropic | `anthropic` | `https://api.anthropic.com` | `claude-sonnet-4-5`, `claude-haiku-4-5`, `claude-opus-4-1` |
| Google Gemini | `gemini` | `https://generativelanguage.googleapis.com/v1beta` | `gemini-2.5-flash`, `gemini-2.5-pro`, `gemini-2.5-flash-lite` |
| OpenRouter | `openrouter` | `https://openrouter.ai/api/v1` | `openai/gpt-4o-mini`, `anthropic/claude-sonnet-4`, `google/gemini-2.5-flash`, `meta-llama/llama-3.3-70b-instruct` |

Setup for each cloud provider:

1. In **AI Writer → Engine & connection**, choose the **Provider**.
2. Leave **Server address** blank to use the default shown above. (For Anthropic the driver calls `/v1/messages`; Gemini uses `/v1beta/models/<model>:streamGenerateContent` or `:generateContent`; OpenRouter uses the OpenAI-compatible chat endpoint.)
3. Enter a **Model** name that your account can use.
4. Paste the **API key** into the **API key** field and press **Save engine**. The key is stored in Windows Credential Manager for the selected provider.
5. Press **Start AI Writer** / **Check again**. The status banner shows **Connected** when ready.

Example config for OpenAI (add the key in the app, never in this file):

```json
{
  "writer": true,
  "writer_provider": "openai",
  "writer_model": "gpt-4o-mini",
  "writer_base_url": "",
  "writer_context_window": 0,
  "writer_vision": "auto"
}
```

The same pattern works for Anthropic (`"writer_provider": "anthropic"`, `"writer_base_url": ""`), Gemini (`"writer_provider": "gemini"`) and OpenRouter (`"writer_provider": "openrouter"`, for example `"writer_model": "openai/gpt-4o-mini"`).

Vision support with cloud APIs is guessed from the model name when `writer_vision` is `auto` (for example names containing `gpt-4o`, `gpt-4.1`, `claude-sonnet`, `claude-opus`, `gemini`, `llava`, `pixtral` or `vision`). Use `on` or `off` to override. The built-in provider list also includes Groq, Together AI, DeepSeek, Mistral, xAI Grok, Moonshot Kimi, Cerebras and Fireworks AI; choose them in the same Provider menu and enter their API key in the same way.

### CLI agents

Murmur can hand the request to a CLI tool installed on this computer instead of calling an HTTP API. The five detected tools are `claude`, `codex`, `opencode`, `kilocode` and `gemini`.

| Tool | `writer_command` | Arguments used when the command has no arguments | Notes |
| --- | --- | --- | --- |
| Claude | `claude` | `-p --output-format text` | Read from stdin and stdout. |
| Codex | `codex` | `exec --skip-git-repo-check -` | Read from stdin and stdout. |
| opencode | `opencode` | `run` | Read from stdin and stdout. |
| kilocode | `kilocode` | `run` | Read from stdin and stdout. |
| Gemini | `gemini` | none | Read from stdin and stdout. |

Setup:

1. Install and sign in to the CLI tool using its own instructions, and make sure its command is on `PATH`.
2. On **AI Writer → Engine & connection**, press **Search again** under **AI on this computer**. Installed tools appear as **Use claude**, **Use codex**, **Use opencode**, **Use kilocode** and **Use gemini**.
3. Press one to save `writer: true`, `writer_provider: "cli"` and `writer_command: "<tool>"`.
4. Or choose **Provider → CLI agent**, enter the **CLI command** (for example `claude`, or a full quoted path if it is not on `PATH`), and press **Save engine**.

Minimal config:

```json
{
  "writer": true,
  "writer_provider": "cli",
  "writer_command": "claude"
}
```

How Murmur invokes the tool:

- The command is parsed with quotes supported (for example `"C:\Tools\my cli.exe" --flag`); an open quote is an error. A command can be up to 400 characters. If the program is not found, the error says it was not found on this computer and suggests installing it or typing its full path in the CLI command.
- For the five known tools, Murmur sends a transcript on stdin: the system prompt, the conversation so far, and “Reply with the assistant message only.” If you give your own arguments after the known program name, those arguments are used instead of the preset arguments.
- For a custom command that is not one of the five known tools, stdin receives a JSON envelope with `system`, `messages`, `tool_protocol` and, for vision requests, `image_path`. stdout may be plain text or a JSON object with a `text` field.
- stdout is limited to 4 MiB. A non-zero exit is reported as an error with the tail of stderr as the detail. The process is stopped if the task is cancelled.
- `writer_vision: "auto"` treats the five known CLI tools as vision-capable. For a screenshot question, Murmur saves a temporary JPEG, adds its path to the prompt and asks the CLI to open it, then removes the temporary file.
- CLI tools run with your Windows account permissions and may have their own tool, network and file permissions. Review each tool’s settings before using it on sensitive data.

### Config file location and portable mode

- Normal data folder: `%APPDATA%\murmur`, with settings in `config.json`, dictation history (`history.jsonl`), notes (`notes.json`), task memory (`task.json`), `vocabulary.json`, reminders (`reminders.json`), computer activity (`activity.json`), file undo (`file_undo.json`), learned recipes (`skills.json`) and downloaded models.
- `DICTATE_CONFIG` overrides the config file path. `DICTATE_DATA_DIR` overrides the data folder.
- If a file named `dictate.portable` sits next to the executable, Murmur stores data in a `dictate-data` folder beside the executable instead.
- Writer API keys typed in the app are stored per provider in Windows Credential Manager under names like `murmur.writer_api_key.<provider>` (the Hugging Face token uses `murmur.hf_token`). When the credential store accepts them, Murmur blanks them before writing `config.json`; if the credential store fails, the key stays in the config file. A key is sent only to the provider you chose.
- Cleanup’s **Smart rewrite** on the Cleanup page has its own provider, model, endpoint and key controls; they are separate from the AI Writer/Murmur `writer_*` settings above.

## 7. Speed, learned recipes and voice

These six features are on by default (voice replies is off) and stay local: none sends screen data, recipes or audio to a network provider unless you already chose one under BYOM.

### Early intent while you speak

While live captions arrive (the Murmur overlay's partial transcript), `early_intent.rs` checks each partial for two safe intents:

- **Open an app** (“abre o bloco de notas”, “open notepad”): lists windows to warm the local app index and, when the active writer is the local engine, calls the local writer once with a one-token prompt so the model loads and its shared system prefix fills the KV cache.
- **Look at the screen** (“onde está…”, “where is…”, “circula…”, “circle…”): reads the cached accessibility tree and runs one OCR pass on the newest ring frame, or on a fresh capture when screen memory is off.

It never clicks, types, opens, or calls a cloud provider, and repeats are rate-limited (one pre-warm per intent every 900 ms). A new request still starts the real turn only after endpointing. Partial captions from `/live/captions` feed it; the hands-free companion sends one finished utterance per request, so its pre-warm only starts with live partial captions.

### Learned recipes (`skills.json`)

When a Murmur task finishes with **Done** (no failed step, no pause, no stop, no confirmation pause), its safe actions are saved in `skills.json` in the data folder (next to `config.json`). Only sequences of two or more steps from this set are stored: `click_control`, `type_text`, `press_key`, `click_at`, `drag`, `scroll`, `focus_window`, `wait`; `write_file`, `run_command`, closes and anything that asks for confirmation are never stored. The file keeps up to 60 recipes keyed by app and normalized request.

On the next request in the same app:

- **Exact request, targets still present**: every target is checked first (the named control resolves and is not destructive, the window exists, click/drag points are inside the window). If all checks pass, the steps run directly in Rust through the normal tool executor. The Activity log shows the steps and the reply says “replayed from a learned recipe”.
- **Similar request or changed window**: the model prompt gets one hint line with the previous working sequence and the normal loop decides what still fits.

Delete `skills.json` to forget all recipes. Recipes are only as safe as the steps stored: destructive-sounding labels are refused during replay, and a step that fails hands the turn back to the model.

### Grounding fallback: UIA → Windows OCR → relative coordinates

`click_control` and `annotate` first use the accessibility tree. When the target is not found there (common in canvas, Electron and custom web controls), Murmur falls back in the same step with no extra model turn:

1. Windows OCR reads the newest ring-buffer frame (or a fresh capture).
2. The requested words are matched as whole words against OCR lines; the closest line wins and its rectangle centre must lie inside the active window.
3. Murmur clicks the centre (or highlights the rectangle), adds an `ocr_fallback` entry to the Activity log beside the tool action, and returns the result to the model.

Destructive labels still stop for confirmation and are never clicked by OCR. This fallback needs **Let Murmur click and type in your apps** on.

### Passive semantic window context

The window block now starts with a one-line semantic hint built from the cached accessibility tree, with no extra capture:

- Chrome, Edge, Firefox, Brave: browser name, tab title and, when an address field exposes it, the site host.
- VS Code, Word, Notepad, Notepad++, Sublime Text, PyCharm, IntelliJ: document name from the title.
- File Explorer: folder name.

Selected text was already included from the app; with this hint, “summarize this page”, “reply to this email” and “explain this error” work without naming the site or file.

### Local inference acceleration

- **Strict per-tool GBNF**: when the request is an action request, the local writer's tool-decision turns and JSON retries send a GBNF grammar generated from the tool schemas (`writer/grammar.rs`): one object per tool with the exact `tool` name and only that tool's argument names, types and choices. Wrong tools, misspelled fields and wrong value types are blocked at sampling time. Plain writing and answer turns are unchanged; BYOM providers that do not support grammar use normal chat.
- **Optional draft model**: when the active local writer is not `qwen3-0.6b`, a complete `qwen3-0.6b` model is installed, and the machine has at least 16 GB RAM, Murmur starts `llama-server` with `--model-draft <qwen3-0.6b file>`. No setting is needed; remove the 0.6B model to turn it off. No draft model was installed during the measurements below.

### Voice replies (TTS) with barge-in

Turn on **Voice replies (TTS)** under **AI Writer → Settings** (`"voice_replies": true` in `config.json`; off by default). When a Murmur task finishes, the reply is split into short sentences and spoken on this PC by the native Windows speech engine (`Windows.Media.SpeechSynthesis.SpeechSynthesizer` through WinRT, no PowerShell child). Synthesis and playback run on one persistent in-process worker: WinRT produces an in-memory WAV, Murmur parses it to PCM and plays it with `waveOut`. Audio is local and never recorded. `GET /voice/state` preloads the engine and audio device while idle and reports `{"speaking": bool}`.

Barge-in: as soon as the companion's microphone VAD detects your voice, it calls `POST /voice/stop`; Murmur resets the audio queue and stops playback in a few milliseconds. While `voice::is_speaking()` is true the companion raises its VAD start threshold so the speaker does not trigger itself, and a clearly louder peak still counts as the user talking. Starting a new request, a reflex command, a confirm prompt or an error also stops speech. `POST /voice/stop` can also be called directly. Long replies are clipped at 500 characters.

### App-aware tone

Each app can get its own writing tone. Built-in defaults: `outlook.exe`, `winword.exe` and `thunderbird.exe` use formal; `discord.exe`, `whatsapp.exe` and `telegram.exe` use casual; `code.exe`, `cursor.exe` and `windowsterminal.exe` use technical. Change any process under **Tone → App tones** in the app, or set `"app_styles": {"discord.exe": "off"}` in `config.json`. Precedence: explicit per-app choice, then an explicit global style, then the built-in app rule. Values: `formal`, `casual`, `excited`, `technical`, `off`. Technical removes filler words, capitalizes the first letter and ends with a period.

### Inline dictation commands

A phrase at the start or end of a dictation is applied before the text is inserted: `"traduz para inglês: <text>"`, `"translate to Portuguese: <text>"` (and `traduzir`/`translate`/`translate this to…` variants), `"<text> torna isto mais formal"`, `"<text> em tópicos"` and their English forms (`make this formal`, `casual`, `in bullets`). Translation uses the active writer provider (local or BYOM); formal, casual and bullets use the built-in style commands. The Activity log marks the turn with an `inline` change. If the rewrite fails, the original text is inserted unchanged.

### Live cursor streaming (AI Writer)

When **Review before inserting** is off, the turn writes at the cursor (`insert_mode: "type"`) and the target app is still in front, the local writer streams tokens from the server: complete words are typed as they arrive, with a short buffer so words are never split. Aborting is immediate: a real key press, mouse click, foreground change or Stop ends the stream and returns the full draft with `"draft": true`. A streamed draft is recorded as one undo step when it finishes; text already typed stays undoable after an abort.

### Companion partials and barge-in during speech

While the companion hears speech it sends the last four seconds of caption text to `POST /live/captions` every ~450 ms (with `x-dictate-window: 1.0`) and checks `POST /reflex` with `commit: false`. Reflex commands (`para`, `stop`, `limpa`, `clear`, arrows) and early intent therefore act while Murmur is still speaking, before the 700 ms silence endpoint. A matched reflex discards that utterance.

### Relative recipes, OCR auto-fallback and process-aware context

- Learned recipes store click and drag points as fractions (`rx`, `ry`, `rx1`…) of the window rectangle, so a replay still works after the window moves or resizes. Old absolute recipes still replay.
- When a window is at least 640×480 and its accessibility tree shows fewer than 3 interactive controls, `click_control` tries Windows OCR before UIA.
- The semantic context line uses the foreground process name, browser domain and document or tab name; English title suffixes are only a fallback for unknown processes.

### Multi-monitor capture, silent actions, visual check and task undo

- **Dynamic multi-monitor DXGI**: the screen watcher follows the monitor of the window in front (`MonitorFromWindow` + `GetMonitorInfoW`), including monitors with negative coordinates. When the front window moves to another monitor, only the old duplication is dropped and the new output is attached; inactive monitors are not captured. The GDI fallback uses the same monitor rectangle.
- **Silent background actions**: turn on **Silent background actions** (`"silent_actions": true` in `config.json`) or ask for an action in the background. Clicks on controls with `InvokePattern` or `SelectionItemPattern` run without moving the pointer or taking focus. Typing into an empty focused field, or the single empty field of a window that is not in front, uses `ValuePattern.SetValue`. When no reliable pattern exists, Murmur falls back to the normal visible glide; it never falls back while the window is not in front.
- **Post-action visual check**: after a click on a link, menu item, tab, list/tree item or navigation button, Murmur watches dirty rects and UI Automation structure events for 160 ms. If nothing changed, it tries Enter, waits again, then tries the OCR fallback; the reply names the alternative that worked. Clicks that open a new window add an `Esc` step to the task undo stack.
- **Task undo**: each new task starts an undo stack. Typed text records `Ctrl+Z` on that window, `focus_window` records the previous foreground window, and opened windows record `Esc`. Say **“undo last task”** or **“desfaz a última tarefa”** (or send it as a request) to revert the stack from the last step backwards. A step that cannot be reverted stops the undo and stays on the stack for a later try. One undo cancels the whole current task sequence.
