import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const read = (p) => readFileSync(join(root, p), "utf8");

test("dictation page offers download and keeps the state", () => {
  const d = read("src/parts/hub-dictate.js");
  assert.match(d, /Download now/);
  assert.match(d, /data-model/);
  assert.match(d, /parakeet/i);
});

test("history page states privacy and shows empty state", () => {
  const h = read("src/parts/hub-history.js");
  assert.match(h, /Nothing leaves this computer/);
  assert.match(h, /No dictations yet|Nothing here yet|empty/i);
});

test("settings page keeps the way forward", () => {
  const s = read("src/parts/hub-settings.js");
  assert.match(s, /You do not need to change these/);
  assert.match(s, /href="#\//);
  assert.match(s, /\/doctor/);
  assert.match(s, /doctorCheck\("Microphone"\)/);
  assert.doesNotMatch(s, /BYOM/);
});

test("settings can forget Murmur's local memory", () => {
  const s = read("src/parts/hub-settings.js");
  assert.match(s, /\/memory\/clear/);
  assert.match(s, /Forget Murmur/);
  assert.match(s, /Forget memory/);
});

test("shortcuts warn about AltGr conflicts", () => {
  const s = read("src/parts/hub-shortcuts.js");
  assert.match(s, /AltGr/);
  assert.match(s, /Ctrl\+Shift\+Space/);
});

test("home asks before screen memory and never turns on app actions by itself", () => {
  const home = read("src/parts/hub-home.js");
  assert.match(home, /screen-consent-on/);
  assert.match(home, /screen-consent-off/);
  assert.match(home, /Let Murmur keep a short screen memory\?/);
  assert.doesNotMatch(home, /writer_actions:\s*true/);
});

test("update page never installs without a click", () => {
  const u = read("src/parts/hub-update.js");
  assert.match(u, /Update now/);
  assert.match(u, /Restart Murmur|release notes/i);
});

test("no external URLs in web sources", () => {
  const all = read("src/parts/hub-home.js") + read("src/parts/hub-boot.js");
  const urls = all.match(/https?:\/\/[^\\"'\s]+/g) || [];
  for (const u of urls) {
    assert.ok(u.includes("127.0.0.1") || u.includes("localhost"), `external url ${u}`);
  }
});

test("local models show a clear hardware label and RAM need", () => {
  const pick = read("src/parts/hub-pick.js");
  assert.match(pick, /row\.tag \+ \(row\.ram_gb \? " · " \+ row\.ram_gb \+ " GB RAM" : ""\)/);
  const view = read("src/parts/hub-writer-view.js");
  assert.match(view, /row\.ram_gb \? " · " \+ row\.ram_gb \+ " GB RAM/);
  assert.match(view, /data-vision-use/);
  assert.match(view, /data-vision-install/);
  assert.doesNotMatch(view, /In use/);
  assert.match(view, /Running now/);
  assert.match(view, /Separate from your writing AI/);
  const engine = read("src/parts/hub-writer-engine.js");
  assert.match(engine, /writerRefreshServer/);
  assert.match(engine, /is not answering yet/);
  const welcome = read("src/parts/hub-welcome.js");
  assert.match(welcome, /hubDiscover\(\)\.then/);
});

test("AI Writer is a set of cards with separate writing and screen vision roles", () => {
  const writer = read("src/parts/hub-writer.js");
  const cards = read("src/parts/hub-writer-cards.js");
  const view = read("src/parts/hub-writer-view.js");
  for (const id of ["writer-card-ai", "writer-card-vision", "writer-card-behaviour", "writer-card-screen", "writer-card-replies", "writer-card-reminders", "writer-card-activity"]) {
    assert.ok(writer.includes(id), id);
  }
  assert.match(cards, /Writes &amp; acts/);
  assert.match(cards, /Looks at screens · helper/);
  assert.match(cards, /Two different jobs/);
  assert.match(view, /writer-vision-mode/);
  assert.match(view, /Automatic choice/);
  assert.match(writer, /writerBindJumps/);
});

test("AI Writer shows the active model and never hardcodes model names", () => {
  const cards = read("src/parts/hub-writer-cards.js");
  const view = read("src/parts/hub-writer-view.js");
  const writer = read("src/parts/hub-writer.js");
  assert.match(cards, /state\.model \|\| hubActiveWriterName\(\)/);
  assert.match(cards, /vision\.selected/);
  for (const source of [cards, view, writer]) {
    assert.doesNotMatch(source, /Qwen3 4B/);
    assert.doesNotMatch(source, /Qwen2\.5-VL 3B/);
  }
});

test("the Murmur page is a console with asks, live steps and recent actions", () => {
  const murmur = read("src/parts/hub-murmur.js");
  const history = read("src/parts/hub-murmur-history.js");
  const companion = read("src/parts/hub-companion.js");
  assert.match(murmur, /Ask Murmur to do something/);
  assert.match(murmur, /\/write"/);
  assert.match(murmur, /\/agent\/state/);
  assert.match(murmur, /\/agent\/resume/);
  assert.match(murmur, /\/agent\/stop/);
  assert.match(murmur, /\/activity/);
  assert.match(murmur, /data-murmur-action="confirm"/);
  assert.match(murmur, /murmur-rule-form/);
  assert.match(murmur, /Recent actions/);
  assert.match(murmur, /murmurBoot\(page\)/);
  assert.match(murmur, /murmurHistoryHtml\(\)/);
  assert.match(murmur, /murmurStepTime\(step\)/);
  assert.match(history, /\/agent\/history/);
  assert.match(history, /Past tasks/);
  assert.match(history, /data-murmur-action="history-open"/);
  assert.match(history, /data-murmur-action="history-again"/);
  assert.match(history, /Ask again/);
  assert.match(companion, /murmurConsoleHtml\(\)/);
  assert.match(companion, /murmurClick\(event, page\)/);
  assert.match(companion, /homeMurmurHtml\(settings\)/);
});

test("the console names each step, recovers from a failed ask, and Home warns about slow models", () => {
  const murmur = read("src/parts/hub-murmur.js");
  const history = read("src/parts/hub-murmur-history.js");
  assert.match(murmur, /murmurRunningView\(state\)/);
  assert.match(history, /Planning/);
  assert.match(history, /Acting/);
  assert.match(murmur, /data-murmur-action="retry"/);
  assert.match(murmur, /request: order/);
  assert.match(history, /function murmurRetry/);
  const home = read("src/parts/hub-home.js");
  assert.match(home, /homeSlowHtml\(\)/);
  assert.match(home, /Slow on this PC/);
  const companion = read("src/parts/companion.js");
  const vad = read("src/parts/companion-vad.js");
  assert.match(companion, /id="companion-status" role="status"/);
  assert.match(vad, /Date\.now\(\) - companionHeardAt > 6e5/);
});

test("the companion can wait for the Hey Murmur wake word", () => {
  const companion = read("src/parts/companion.js");
  assert.match(companion, /function companionWakeText/);
  assert.match(companion, /companionWakeOn\(\)/);
  assert.match(companion, /Say 'Hey Murmur'/);
  const vad = read("src/parts/companion-vad.js");
  assert.match(vad, /companionWakeArmed && !reflex/);
  const dots = read("src/parts/dots.js");
  assert.match(dots, /wake: false/);
  const page = read("src/parts/hub-companion.js");
  assert.match(page, /companion-wake-toggle/);
  assert.match(page, /Wait for Hey Murmur/);
});

test("full duplex shows live words and takes text while Murmur works", () => {
  const companion = read("src/parts/companion.js");
  const vad = read("src/parts/companion-vad.js");
  assert.match(companion, /function companionHearLine/);
  assert.match(companion, /Listening while acting… /);
  assert.match(vad, /companionReply = companionHearLine\(companionLive\)/);
  assert.match(companion, /function companionOrderSend/);
  assert.match(companion, /companionOrderSend\(text\)/);
  assert.doesNotMatch(companion, /send\.disabled = companionWorking/);
  const murmur = read("src/parts/hub-murmur.js");
  const history = read("src/parts/hub-murmur-history.js");
  assert.match(murmur, /murmurHeardHtml\(state\)/);
  assert.match(murmur, /murmurSteer\(page, order\)/);
  assert.match(history, /function murmurSteer/);
  assert.match(history, /function murmurReplaceOrder/);
  assert.match(history, /Hearing/);
  const start = history.indexOf("  function murmurReplaceOrder");
  const end = history.indexOf("  async function murmurSteer");
  assert.ok(start !== -1 && end > start);
  const replace = new Function(`${history.slice(start, end)}; return murmurReplaceOrder;`)();
  assert.equal(replace("Stop, open Notepad"), "open notepad");
  assert.equal(replace("stop"), "");
  assert.equal(replace("stop listening"), "");
});

test("CLI tools show a detected indicator from the PATH check", () => {
  const pick = read("src/parts/hub-pick.js");
  assert.match(pick, /Detected on your PC/);
  assert.match(pick, /hubToolFound/);
  const welcomeView = read("src/parts/hub-welcome-view.js");
  assert.match(welcomeView, /Detected on your PC/);
});
