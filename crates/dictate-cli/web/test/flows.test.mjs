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
  assert.match(view, /recommended\.ram_gb/);
  const engine = read("src/parts/hub-writer-engine.js");
  assert.match(engine, /writerRefreshServer/);
  assert.match(engine, /is not answering yet/);
  const welcome = read("src/parts/hub-welcome.js");
  assert.match(welcome, /hubDiscover\(\)\.then/);
});

test("CLI tools show a detected indicator from the PATH check", () => {
  const pick = read("src/parts/hub-pick.js");
  assert.match(pick, /Detected on your PC/);
  assert.match(pick, /hubToolFound/);
  const welcomeView = read("src/parts/hub-welcome-view.js");
  assert.match(welcomeView, /Detected on your PC/);
});
