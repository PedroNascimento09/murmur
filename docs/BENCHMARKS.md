# Benchmarks

Every claim about a language is limited to the models installed on the machine under test. Each claim names the languages and the measured result for each.

## How results are measured

- Recorded speech, one file per language, transcribed with the exact model build shipped in `catalog/models.json`.
- Command: `python engines/cascade/scripts/stt_bench.py speech.wav --backend parakeet --dir <model dir> --language <code> --reference truth.txt --out report.json`. The JSON report records the machine, model, sample count, timings, text and scores; commit it next to the table so anyone can re-render the numbers.
- Metric: word error rate (WER) against a human transcript, computed on lower-case text with punctuation removed. The formatted WER keeps case and punctuation, and CER is scored on characters. Lower is better.
- Zero-edit: the share of utterances that need no edit at all. A result is zero-edit when the normalized text matches the human transcript word for word (same normalization as WER). Report it as a percentage over the utterances in the set, for example `12/20 = 60% zero-edit`. A single `stt_bench.py` run reports `zero_edit: true/false` for that utterance.
- Speed: real-time factor (RTF) on the test machine. Lower is better. The JSON report also carries `p50_seconds` and `p95_seconds` over the runs, so a slow tail is visible in the same file as the mean.
- Stop to text in the app: the time from end of speech to text on screen is not what `stt_bench.py` measures. `stt_bench.py` times offline decoding only. The full path is measured by the app itself: Settings shows **Speed on this PC** (median and P95 of `stt_ms` since Murmur started, from `GET /health/perf`). To compare with a competitor on the same audio, record the same clip in both apps, then read this median and P95 next to the competitor's published budget. Wispr Flow publishes a budget of under 700 ms end to end; Murmur's number is the measured one on your machine, never an estimate.
- Every row names the language, the model, the sample (clips or words) and the date. A run without a committed reference transcript and JSON report is not a benchmark result.

## Current results (local machine, recorded Portuguese speech)

| Model | WER | RTF | Languages measured |
| ----- | --- | --- | ------------------ |
| Parakeet TDT 0.6B v3 | 0.243 | 0.21 | pt |
| Whisper base | 0.377 | 0.24 | pt |

Do not claim results for languages that were not measured. Add a row only after running the model on that language's test file and publishing the result here.

## Desktop tasks

`scripts/osworld_harness.py` posts each task to a running Murmur (`POST /write`) and scores one check per task: a file exists, a file holds a text, or the reply holds a text. It records the time to the first step, the total time and the pass or fail result for each task, then prints a summary and can save a JSON report.

No task run is recorded here yet. The harness now reports median and P95 for first step and total time, accepts `--machine` and `--model` so the JSON report carries them, and counts a folder as existing for the `create-folder` task. Run it with Murmur running and a model ready:

```sh
python scripts/osworld_harness.py --tasks scripts/osworld_tasks.json --machine "<machine>" --model "<model>" --out report.json
```

Commit the JSON report next to the table, then add a row with the machine, the model, the task count, the success rate, the median and P95 first-step times and the median and P95 total times. Do not compare with a competitor number from a different task set; use the same tasks on both sides.

## Screen eyes and silent router (local machine)

Machine: Windows desktop, 1920×1080 screen, AMD Radeon RX 6500 XT, 16 GB RAM (17,102,360,576 bytes from `GlobalMemoryStatusEx`). Release build. Numbers below were measured on this machine only; none are estimates.

### Phase 1 and 2: DXGI capture ring (measured earlier)

| Scenario | CPU | Cost per shot | Latency (change → frame) |
| -------- | --- | ------------- | ------------------------ |
| Static screen | 0.000% | — | — |
| 96×96 region at 2 fps | 1.56% | 7.8 ms | 24–26 ms |
| Full screen at 2 fps | 4.05% | 20.8 ms | 24–26 ms |

Memory added by the eyes worker: about 40 MB. Capture starts with DXGI only.

### Phase 3: `inspect_screen` router (measured with a foreground browser window showing video, frame 1280×693)

| Step | Measured result |
| ---- | --------------- |
| UIA read, first call (cache cold) | 37.8 ms and 129.9 ms in two runs |
| UIA read, cache hit | 0.10–0.15 ms average over 10 calls |
| GDI full window capture (fallback) | 62.5 ms and 99.1 ms average over 10 calls in two runs |
| Ring buffer: full JPEG decode | 0.04–0.12 ms average over 20 calls |
| Ring buffer: 96×96 region crop and re-encode | 5.0–5.6 ms average over 20 calls |
| Windows OCR, full 1280×693 frame | 186 ms first call; 122–132 ms warm average (16 lines) |
| Windows OCR, empty 600×200 region | 3.2 ms average over 5 calls |
| `inspect_screen` control question ("where is the Save button?") | 0.2 ms average over 5 calls (cached UIA) |
| `inspect_screen` text question ("read the text on the screen") | 83.1 ms average over 5 calls (Windows OCR) |
| `inspect_screen` visual question, no vision model installed | 92.7 ms average over 5 calls (honest OCR fallback) |
| `inspect_screen` with `region` 96×96 from the ring | 15.1 ms average over 5 calls |
| `inspect_screen` with `seconds_ago: 2` when the ring held under 2 s of shots | Error in 0.0 ms ("The screen history does not reach back 2 seconds yet.") |

One defect was found and fixed while measuring: Windows OCR needed `DataWriter.StoreAsync` before `FlushAsync`; without it the in-memory stream was empty and `BitmapDecoder` failed with `0x88982F50`. After the fix OCR returned 16 text lines from the live window.

### Phase 4: vision slot 8178

Not measured: no vision GGUF profile was downloaded on this machine during this work. `GET /eyes/vision` reported `available: false`, `recommended: "qwen25vl3b"` and `ram_bytes: 17102360576`; the 8178 server load time, idle unload and answer latency still need a real run after installing a profile.

### Phase 5: early intent, learned recipes and grammar (measured with release build)

Same machine, 1920×1080 screen, 16 GB RAM, Chrome in front (1280×693 window, YouTube page), writer model Qwen3 4B installed locally, `qwen3-0.6b` draft model **not** installed. Each row is a real run made while implementing these features; probes were removed afterwards.

| Scenario | Measured result |
| -------- | --------------- |
| Early-intent classification per live partial (20,000 iterations per phrase) | 0.77–3.32 µs per call (4 phrases, Portuguese and English) |
| Learned recipe lookup, exact match (`skills::find`, 21 recipes, 4,608-byte file) | 0.276 ms average over 500 calls |
| Learned recipe hint line (`skills::hint`, same file) | 0.242 ms average over 500 calls |
| Local writer, plain tool-decision prompt vs grammar-guarded prompt (`chat_json`), round 1 | plain 676 ms; grammar 406 ms, valid JSON |
| Same prompts, round 2 (server warm) | plain 404 ms; grammar 404 ms, valid JSON |
| `warm_prefix` (load Qwen3 4B + prefill shared system prefix, one-token reply) | 19,596 ms including cold model load |
| OCR fallback lookup on live Chrome window (`ocr_find("save")`, no match on page) | 151.9 ms (one OCR pass + word matching) |
| Semantic line on cached screen | Not measured live: **Let Murmur click and type in your apps** was off, so `screen::semantic` returned empty; unit tests cover Chrome, Edge, Firefox, Brave, VS Code, Word, Explorer, unknown titles. Reading the cached window adds no second UIA call. |

Limits of these numbers:

- The draft model was not downloaded on this machine, so speculative decoding was not measured; only the enabling rule (model installed, active model different, RAM ≥ 16 GB) is unit-tested.
- The grammar numbers are single runs on one machine, not a speed claim; the measured gain is valid JSON on the first reply.
- OCR fallback hit path was not clicked live because screen actions were off; the lookup cost is the OCR pass shown above and the click reuses the existing `click_now` path.
- Learned recipe replay was checked by unit tests and code paths, not by a live multi-step desktop task.
- Spoken replies (TTS) were removed after this phase; the earlier SAPI and WinRT speech rows are not part of the current build.

### Phase 6: strict GBNF and helper costs (measured with release build)

Same machine, 16 GB RAM, writer model Qwen3 4B installed locally, release test build. Probes were removed afterwards. The TTS rows measured before spoken replies were removed are not listed.

| Scenario | Measured result |
| -------- | --------------- |
| Strict per-tool grammar size (`writer::grammar::tool_grammar`) | 8,807 bytes, 131 rules |
| Local writer with strict grammar, round 1 (server warm): first token / total for 3 prompts | 189.0 / 238.0 / 249.9 ms first token; 928.3 / 1060.0 / 1140.4 ms total |
| Same prompts, first call after cold model load | 11,420.5 ms first token, 11,934.2 ms total (includes model load) |
| Strict grammar output check (3 prompts) | valid JSON and `Call::parse` accepted all 6 outputs |
| App tone resolution (`style::resolve`, 10,000 iterations) | 0.145 µs per call |
| Inline command parsing (`inline::parse`, 10,000 iterations) | 2.148 µs per call |

Limits of these numbers:

- Live cursor streaming typing, companion partials during speech and VAD anti-echo were checked by unit tests and code review, not end-to-end in a real app with a microphone and speaker; the abort path and undo grouping have unit coverage only.
- Relative recipe replay, automatic OCR fallback and the process-aware semantic hint are covered by unit tests; they were not replayed on a live multi-step desktop task.
- The new app-tone section in the Tone dialog was not visually checked, and the CSS budget was not re-measured after its styles were added.
- Spoken replies (TTS) are no longer part of Murmur; WinRT speech and its timings were removed with the feature.

### Phase 7: multi-monitor capture, silent UIA actions, visual check and task undo

Not measured live yet; these rows are checked by unit tests and must be measured with the release build on a multi-monitor desktop:

- Multi-monitor DXGI switch and negative-coordinate monitor selection (unit test covers the output-matching rule only).
- Silent `InvokePattern` / `SelectionItemPattern` / `ValuePattern` actions on a real window, including fallback to the visible glide.
- Post-action visual check: 160 ms dirty-rect window, Enter retry, OCR fallback, and modal-open detection.
- Task undo on real windows: `Ctrl+Z`, previous-window restore, `Esc`, and the voice commands in Portuguese and English.

### Phase 8: Set-of-Mark, adaptive typing, anchors, guards and retries

Not measured live yet; these rows are checked by unit tests and must be measured with the release build:

- Set-of-Mark overlay drawing time, vision answer accuracy with numbered marks, and `click_mark` on real icon-only apps.
- Adaptive clipboard typing on Notion, Google Docs, Slack and WhatsApp Web with accented text, emoji and long multi-paragraph input, including clipboard restore timing.
- Anchor replay when a sidebar opens or a responsive window changes width.
- Modifier-only key presses and Ctrl+Alt Murmur shortcuts during an acting task.
- Companion live status latency from speech start or command to visible `Listening` / `Thinking` / `Acting: <step>` (poll interval 70 ms; end-to-end latency not measured).
- Adaptive wait settling time on real page loads and app launches.
- Disabled/offscreen control messages on real UIA dialogs.
- External provider retry delays on real 429/503 responses and local fallback when the network is offline.
