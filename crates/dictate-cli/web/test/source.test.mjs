import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { jsParts, windowParts, cssParts } from "../src/order.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");

test("every listed part exists", () => {
  for (const name of jsParts) assert.ok(existsSync(join(root, "src/parts", `${name}.js`)), name);
  for (const name of windowParts) assert.ok(existsSync(join(root, "src/parts", `${name}.js`)), name);
  for (const name of cssParts) assert.ok(existsSync(join(root, "src/styles", `${name}.css`)), name);
});

test("parts stay under the 400 line limit", () => {
  const all = [
    ...jsParts.map((name) => `src/parts/${name}.js`),
    ...windowParts.map((name) => `src/parts/${name}.js`),
    ...cssParts.map((name) => `src/styles/${name}.css`)
  ];
  for (const path of all) {
    const lines = readFileSync(join(root, path), "utf8").replace(/\n$/, "").split("\n").length;
    assert.ok(lines <= 400, `${path} has ${lines} lines`);
  }
});

test("shortcut fallbacks match the real defaults", () => {
  for (const name of jsParts) {
    const text = readFileSync(join(root, "src/parts", `${name}.js`), "utf8");
    assert.doesNotMatch(text, /Ctrl\+Shift\+D/, name);
  }
  const shortcuts = readFileSync(join(root, "src/parts/hub-shortcuts.js"), "utf8");
  assert.match(shortcuts, /shortcut: "Ctrl\+Alt\+D"/);
  assert.match(shortcuts, /copy_shortcut: ""/);
  assert.match(shortcuts, /panic_stop_shortcut: "Ctrl\+Alt\+Backspace"/);
});

test("the review diff marks removed and added words in order", () => {
  const source = readFileSync(join(root, "src/parts/companion.js"), "utf8");
  const start = source.indexOf("  function wordDiff");
  const end = source.indexOf("  function companionDiffHtml");
  assert.ok(start !== -1 && end > start);
  const wordDiff = new Function(`${source.slice(start, end)}; return wordDiff;`)();
  assert.deepEqual(wordDiff("the cat sat", "the dog sat"), [[0, "the"], [-1, "cat"], [1, "dog"], [0, "sat"]]);
  assert.deepEqual(wordDiff("", "new words"), [[1, "new"], [1, "words"]]);
  assert.deepEqual(wordDiff("same words", "same words"), [[0, "same"], [0, "words"]]);
});

test("the command palette covers settings, models, snippets, history and actions", () => {
  const palette = readFileSync(join(root, "src/parts/hub-command.js"), "utf8");
  for (const key of ["silent_actions", "screen_memory", "cursor_speed", "snippets", "hub.history", "Health check", "Undo last file", "Undo last task", "Clear overlay"]) {
    assert.ok(palette.includes(key), key);
  }
});

test("the island keeps dictation and post-processing", () => {
  const island = readFileSync(join(root, "src/parts/island.js"), "utf8");
  assert.match(island, /\/dictate/);
  assert.match(island, /\/insert/);
  assert.match(island, /\/live\/captions/);
  assert.match(island, /Cleanup/);
  assert.doesNotMatch(island, /\/write/);
});

test("dictation words go to the cursor instead of the island", () => {
  const island = readFileSync(join(root, "src/parts/island.js"), "utf8");
  assert.doesNotMatch(island, /islandShowLive\(text\)/);
  assert.doesNotMatch(island, /islandShowLive\(islandLive/);
  assert.match(island, /islandLiveInsert = Boolean\(prefs\.live_type\)/);
  assert.match(island, /replace: islandLiveText/);
  assert.doesNotMatch(island, /play_tone|islandTone\(/);
  assert.match(island, /\/dictate\/begin/);
  assert.match(island, /islandLiveDone/);
});

test("the companion returns to listening after an error", () => {
  const companion = readFileSync(join(root, "src/parts/companion.js"), "utf8") + readFileSync(join(root, "src/parts/companion-vad.js"), "utf8");
  assert.match(companion, /function companionSettleTurn\(kind\)[\s\S]*?companionSetPhase\("listening"\)/);
  assert.match(companion, /kind === "error" \? 2200/);
  assert.doesNotMatch(companion, /Needs a look/);
  assert.match(companion, /error: "Failed"/);
  const errorPhase = companion.indexOf('companionSetPhase("error")');
  assert.ok(errorPhase >= 0);
  assert.match(companion.slice(errorPhase), /companionSettleTurn\("error"\)/);
});

test("the companion keeps Murmur continuous listening", () => {
  const companion = readFileSync(join(root, "src/parts/companion.js"), "utf8") + readFileSync(join(root, "src/parts/companion-vad.js"), "utf8");
  assert.match(companion, /\/dictate/);
  assert.match(companion, /\/write/);
  assert.match(companion, /\/reflex/);
  assert.match(companion, /\/agent\/state/);
  assert.match(companion, /Listening/);
  assert.match(companion, /Generating/);
  assert.match(companion, /Acting/);
  assert.match(companion, /stop listening/);
  assert.match(companion, /dblclick/);
  assert.match(companion, /dictateCompanionListen/);
  assert.match(companion, /\/computer\/listen/);
  const surfaces = readFileSync(join(root, "src/parts/surfaces.js"), "utf8");
  assert.match(surfaces, /echoCancellation: true/);
  assert.match(surfaces, /noiseSuppression: true/);
});

test("the old features are gone from the web sources", () => {
  const all = [
    ...jsParts.map((name) => `src/parts/${name}.js`),
    ...windowParts.map((name) => `src/parts/${name}.js`)
  ].map((path) => readFileSync(join(root, path), "utf8")).join("\n");
  for (const gone of ["/voices", "/live/translate", "/meeting", "/profiles", "captionsStart", "bootCaptions"]) {
    assert.equal(all.includes(gone), false, gone);
  }
});

test("the welcome flow is the first run and saves each choice", () => {
  const welcome = readFileSync(join(root, "src/parts/hub-welcome.js"), "utf8");
  const flow = readFileSync(join(root, "src/parts/hub-welcome-flow.js"), "utf8");
  assert.match(flow, /\/models\/download/);
  assert.match(flow, /\/write\/install/);
  assert.match(welcome, /onboarding_done: true/);
  assert.match(welcome, /getUserMedia/);
  const boot = readFileSync(join(root, "src/parts/hub-boot.js"), "utf8");
  assert.match(boot, /welcome: bootWelcome/);
  assert.match(boot, /needsWelcome/);
});

test("the home page says what is ready in plain words", () => {
  const home = readFileSync(join(root, "src/parts/hub-home.js"), "utf8");
  assert.match(home, /homeSetupHtml/);
  assert.match(home, /Almost there/);
  assert.match(home, /downloading, it finishes on its own/);
  const dictate = readFileSync(join(root, "src/parts/hub-dictate.js"), "utf8");
  assert.match(dictate, /Murmur Pick/);
  assert.match(dictate, /parakeet/);
  assert.match(dictate, /Download now/);
  assert.match(dictate, /downloadAction/);
  const boot = readFileSync(join(root, "src/parts/hub-boot.js"), "utf8");
  assert.doesNotMatch(boot, /Pipeline/);
  assert.match(boot, /Cleanup/);
});

test("every page explains itself in plain words", () => {
  const post = readFileSync(join(root, "src/parts/hub-post.js"), "utf8");
  assert.match(post, /Smart rewrite/);
  const history = readFileSync(join(root, "src/parts/hub-history.js"), "utf8");
  assert.match(history, /Nothing leaves this computer/);
  const settings = readFileSync(join(root, "src/parts/hub-settings.js"), "utf8");
  assert.match(settings, /You do not need to change these/);
  const welcome = readFileSync(join(root, "src/parts/hub-welcome.js"), "utf8");
  const welcomeView = readFileSync(join(root, "src/parts/hub-welcome-view.js"), "utf8");
  assert.doesNotMatch(welcomeView, /homeStage/);
  assert.match(welcome, /Dots\.mount/);
  assert.match(welcomeView, /welcomeProgress/);
  assert.match(welcome, /welcome-skip/);
  assert.match(welcome, /onboarding/);
});

test("cleanup finds local models and Murmur says when a key is missing", () => {
  const post = readFileSync(join(root, "src/parts/hub-post.js"), "utf8");
  const post2 = readFileSync(join(root, "src/parts/hub-post2.js"), "utf8");
  assert.match(post, /intelDiscoverHtml/);
  assert.match(post, /\/intelligence\/discover/);
  assert.match(post2, /data-intel-local-model/);
  const writer = readFileSync(join(root, "src/parts/hub-writer.js"), "utf8");
  assert.match(writer, /needsKey/);
  assert.match(writer, /Add an API key/);
});

test("the home page opens the island through the app command", () => {
  const home = readFileSync(join(root, "src/parts/hub-home.js"), "utf8");
  const boot = readFileSync(join(root, "src/parts/hub-boot.js"), "utf8");
  assert.match(home, /show_island", \{ listen: false \}/);
  assert.match(boot, /show_island", \{ listen: false \}/);
  assert.match(home, /data-home-language/);
  assert.match(boot, /hubRefreshHome/);
  assert.match(home, /data-go="dictate"/);
  assert.match(home, /data-go="post"/);
  assert.match(home, /data-go="writer"/);
});

test("speaking over a running task shows listening until the poll resumes", () => {
  const companion = readFileSync(join(root, "src/parts/companion.js"), "utf8");
  const vad = readFileSync(join(root, "src/parts/companion-vad.js"), "utf8");
  assert.match(vad, /Listening while acting/);
  assert.match(companion, /companionVad && companionVad\.speech\) return/);
});

test("stop and a new order replaces the running task in one sentence", () => {
  const companion = readFileSync(join(root, "src/parts/companion.js"), "utf8");
  const vad = readFileSync(join(root, "src/parts/companion-vad.js"), "utf8");
  const foldStart = companion.indexOf("  function companionFold");
  const replaceEnd = companion.indexOf("  function companionNoiseText");
  assert.ok(foldStart !== -1 && replaceEnd > foldStart);
  const bundle = new Function(`${companion.slice(foldStart, replaceEnd)}; return { fold: companionFold, replace: companionReplaceOrder };`)();
  assert.equal(bundle.replace("Stop, open Notepad"), "open notepad");
  assert.equal(bundle.replace("halt, check the calendar"), "check the calendar");
  assert.equal(bundle.replace("stop"), "");
  assert.equal(bundle.replace("stop listening"), "");
  assert.equal(bundle.replace("pause, open Notepad"), "");
  assert.match(vad, /companionReplaceOrder\(text\)/);
  assert.match(vad, /\/decide/);
  assert.match(vad, /in_call_blocked/);
  assert.match(vad, /companionStop\(\)[\s;]*companionTurn\(rest, true\)/);
});

test("the companion tracks noise slowly and never speaks replies", () => {
  const companion = readFileSync(join(root, "src/parts/companion.js"), "utf8");
  const vad = readFileSync(join(root, "src/parts/companion-vad.js"), "utf8");
  assert.match(vad, /companionNoiseFloor \* 0\.97 \+ peak \* 0\.03/);
  assert.doesNotMatch(vad, /\/voice\//);
  assert.doesNotMatch(companion, /companionVoice/);
  const writer = readFileSync(join(root, "src/parts/hub-writer-view.js"), "utf8");
  assert.doesNotMatch(writer, /voice_replies/);
});
