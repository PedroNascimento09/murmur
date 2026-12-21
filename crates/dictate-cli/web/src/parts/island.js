  var islandBars = [];
  for (var islandIndex = 0; islandIndex < 20; islandIndex += 1) islandBars.push(0);
  var islandPeak = 0, islandSmooth = 0, islandInk = "", islandRest = 0;
  var islandLiveText = "", islandLiveShown = "", islandLiveStable = "", islandLiveSent = 0, islandLastText = "", islandLiveToken = 0, islandLivePromise = null;
  var islandLiveBusy = false, islandLiveTimer = 0, islandSheetTimer = 0, islandInsertMode = "paste", islandLiveInsert = false, islandStyle = "", islandLang = "en";
  var islandRun = 0, islandStopPending = false, islandPeek = false;
  var ISLAND_TONES = [["formal", "Formal", "Capitals, full stop.", "Meet me at ten?"], ["casual", "Casual", "Lowercase, no full stop.", "meet me at ten"], ["excited", "Excited", "Ends with an exclamation.", "Meet me at ten!"]];
  var ISLAND_LANGUAGES = [["en", "English"], ["es", "Spanish"], ["fr", "French"], ["de", "German"], ["it", "Italian"], ["pt", "Portuguese"], ["nl", "Dutch"], ["pl", "Polish"], ["ru", "Russian"], ["tr", "Turkish"], ["uk", "Ukrainian"], ["sv", "Swedish"], ["da", "Danish"], ["no", "Norwegian"], ["fi", "Finnish"], ["cs", "Czech"], ["sk", "Slovak"], ["el", "Greek"], ["hu", "Hungarian"], ["ro", "Romanian"], ["ca", "Catalan"], ["ar", "Arabic"], ["hi", "Hindi"], ["ja", "Japanese"], ["ko", "Korean"], ["zh", "Chinese"]];
  function islandStored(key, on) { try { if (on === undefined) return localStorage.getItem(key); localStorage.setItem(key, on ? "on" : "off"); } catch (error) { void error; } }
  function islandReset() { islandRun += 1; islandStopPending = false; islandLiveToken += 1; islandLiveStop(); islandLiveText = ""; islandLiveShown = ""; islandLiveStable = ""; islandLiveSent = 0; islandShowLive(""); }
  function islandShowLive(text) { var node = el("island-live-text"); if (node) node.textContent = text || ""; }
  function islandLangName(code) { var found = ISLAND_LANGUAGES.filter(function (pair) { return pair[0] === code; })[0]; return found ? found[1] : String(code || "").toUpperCase(); }
  function islandToneName(style) { var found = ISLAND_TONES.filter(function (row) { return row[0] === style; })[0]; return found ? found[1] : "As spoken"; }
  function islandInvoke() { var tauri = window.__TAURI__ && window.__TAURI__.core; return tauri && tauri.invoke ? tauri.invoke : window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke; }
  function islandTone(kind) { var invoke = islandInvoke(); if (invoke) invoke("play_tone", { kind: kind }).catch(function () {}); }
  async function islandLiveStep() {
    if (!surfaceMic || islandLiveBusy) return;
    var run = islandLiveToken;
    islandLivePromise = (async function () {
      try {
        var from = islandLiveSent, end = surfaceMic.count();
        if (end <= from) return;
        var wav = surfaceMic.take(from), text = hearText(await hearPieces(wav, "6"));
        if (run !== islandLiveToken) return;
        islandLiveSent = end;
        if (!text || text === islandLiveShown) return;
        islandLiveShown = text; islandShowLive(text);
        if (!islandLiveInsert) return;
        try { await api("/insert", { method: "POST", body: JSON.stringify({ text: text, replace: islandLiveText, live: true }) }); if (run === islandLiveToken) islandLiveText = text; } catch (error) { islandLiveInsert = false; }
      } catch (error) { void error; }
    })();
    islandLiveBusy = true;
    try { await islandLivePromise; } finally { islandLiveBusy = false; }
  }
  function islandLiveStop() { if (islandLiveTimer) clearInterval(islandLiveTimer); islandLiveTimer = 0; islandLiveInsert = false; }
  async function islandLiveWait() { if (islandLiveBusy && islandLivePromise) { try { await islandLivePromise; } catch (error) { void error; } } }
  async function hearPieces(wav, window) { var answer = await api("/live/captions", { method: "POST", body: wav, headers: { "content-type": "audio/wav", "x-dictate-window": window } }); return (answer && answer.pieces) || []; }
  function hearText(pieces) {
    var full = "", stable = "";
    (pieces || []).forEach(function (piece) {
      var text = String(piece.text || "").trim(); if (!text) return;
      if (piece.state === "final" || piece.state === "corrected" || piece.state === "partial") full = text;
      else if (piece.state === "stable") stable = stable ? stable + " " + text : text;
    });
    islandLiveStable = full ? "" : islandLiveStable ? islandLiveStable + " " + stable : stable;
    return full || islandLiveStable;
  }
  function islandPolish() { return islandStored("dictate.island.polish") !== "off"; }
  function islandPolishSet(on) { var box = el("island-polish"); if (box) box.checked = on; islandStored("dictate.island.polish", on); }
  function islandNewline() { return islandStored("dictate.island.newline") === "on"; }
  function islandNewlineSet(on) { var box = el("island-newline"); if (box) box.checked = on; islandStored("dictate.island.newline", on); }
  function islandStyleSet(style) {
    islandStyle = style || "";
    document.querySelectorAll("#island-tones [data-style]").forEach(function (button) {
      button.setAttribute("aria-pressed", button.dataset.style === islandStyle ? "true" : "false");
    });
    var name = el("island-tone-name"); if (name) name.textContent = islandToneName(islandStyle);
    api("/style", { method: "POST", body: JSON.stringify({ style: islandStyle }) }).catch(function () {});
  }
  function islandFocus(on) { var invoke = islandInvoke(); if (!invoke) return; invoke("island_focus", { on: on }).catch(function () {}); }
  function islandHit() {
    var pill = el("island-pill");
    surfaceHit([pill && pill.dataset.phase !== "idle" ? pill : null, el("island-lang-pop")]);
  }
  function islandPaint(phase) {
    var pill = el("island-pill");
    if (pill) pill.dataset.phase = phase;
    if (phase !== "options") { islandSheetStop(); islandPanel(false); }
    var pop = el("island-lang-pop"); if (pop && phase !== "options") { pop.hidden = true; var btn = el("island-language"); if (btn) btn.setAttribute("aria-expanded", "false"); }
    islandFocus(phase === "options" && !islandPeek);
    islandHit();
  }
  function islandFail(text) { islandPaint("error"); var node = document.querySelector(".island-error-text"); if (node) node.textContent = text; islandSay(text); islandTone("error"); if (islandRest) clearTimeout(islandRest); islandRest = setTimeout(islandHide, 4000); }
  function islandSay(text) { var node = el("island-say"); if (node) node.textContent = text || ""; }
  function islandSaid(text, life) { var written = el("island-done-text"); if (written) written.textContent = text; islandSay(text); islandPaint("done"); setTimeout(islandHide, life); }
  function islandDraw() {
    var canvas = el("island-wave"); if (!canvas || !canvas.getContext) return;
    islandPeak = Math.max(islandPeak * 0.82, surfaceLevel); islandSmooth = islandSmooth * 0.55 + islandPeak * 0.45;
    islandBars.push(islandSmooth); islandBars.shift();
    var context = canvas.getContext("2d"); context.clearRect(0, 0, canvas.width, canvas.height);
    if (!islandInk) islandInk = getComputedStyle(document.documentElement).getPropertyValue("--ink").trim(); context.fillStyle = islandInk || "#f6f3ec";
    if (islandPeak < 0.012) { context.globalAlpha = 0.45; context.fillRect(2, 10, 56, 2); context.globalAlpha = 1; return; }
    islandBars.forEach(function (value, index) { var height = Math.max(2, Math.min(14, Math.sqrt(value) * 17)); context.globalAlpha = 0.5 + (index / islandBars.length) * 0.5; context.fillRect(index * 3, (22 - height) / 2, 2, height); }); context.globalAlpha = 1;
  }
  function islandRestart() { if (islandRest) clearTimeout(islandRest); islandRest = 0; islandReset(); if (surfaceMic) surfaceMic.stop(false); surfaceMic = null; }
  function islandResting(phase, life) { if (surfaceBusy) return; islandRestart(); islandPaint(phase); islandRest = setTimeout(islandHide, life); }
  function islandOptions(peek) {
    islandPanel(false);
    if (navigator.mediaDevices && navigator.mediaDevices.enumerateDevices) navigator.mediaDevices.enumerateDevices().then(function (devices) { if (!devices.some(function (device) { return device.kind === "audioinput"; })) islandFail("No microphone found. Connect one and press Start again."); }).catch(function () {});
    islandPeek = Boolean(peek);
    islandResting("options", 25000); islandPeek = false; islandPolishSet(islandPolish()); islandNewlineSet(islandNewline());
    api("/settings", { fresh: true }).then(function (prefs) {
      islandStyle = String((prefs && prefs.style) || ""); islandLang = String((prefs && prefs.from) || "en");
      islandStyleSet(islandStyle); var name = el("island-language-name"); if (name) name.textContent = islandLangName(islandLang);
    }).catch(function () {});
  }
  function islandLanguage() {
    var pop = el("island-lang-pop"), button = el("island-language");
    if (!pop) return;
    if (!pop.innerHTML) pop.innerHTML = ISLAND_LANGUAGES.map(function (pair) { return '<button type="button" role="menuitemradio" class="island-lang-item" data-lang="' + esc(pair[0]) + '" aria-checked="' + (pair[0] === islandLang ? "true" : "false") + '">' + esc(pair[1]) + "</button>"; }).join("");
    pop.querySelectorAll("[data-lang]").forEach(function (item) { item.setAttribute("aria-checked", item.dataset.lang === islandLang ? "true" : "false"); });
    pop.hidden = !pop.hidden;
    if (!pop.hidden) pop.scrollTop = 0;
    if (button) button.setAttribute("aria-expanded", pop.hidden ? "false" : "true");
    if (!pop.hidden && islandRest) { clearTimeout(islandRest); islandRest = 0; }
    islandHit();
  }
  async function islandPickLanguage(code) {
    try {
      await api("/settings", { method: "POST", body: JSON.stringify({ from: code }) });
      islandLang = code; var name = el("island-language-name"); if (name) name.textContent = islandLangName(code);
      var pop = el("island-lang-pop"); if (pop) pop.hidden = true; var btn = el("island-language"); if (btn) btn.setAttribute("aria-expanded", "false");
      islandHit();
      if (islandRest) clearTimeout(islandRest); islandRest = setTimeout(islandHide, 25000);
    } catch (error) { islandFail((error && error.message) || "Could not change the language."); }
  }
  async function islandBegin() {
    if (islandRest) clearTimeout(islandRest); islandRest = 0; clearTimeout(islandHide.timer);
    if (surfaceMic || surfaceBusy) { islandPaint("listening"); return; }
    surfaceBusy = true; islandReset(); var run = islandRun; islandPaint("listening"); islandDraw();
    try {
      var mic = await surfaceListen(0, function (frame) { if (frame.level !== undefined) islandDraw(); }, true);
      if (run !== islandRun) { try { mic.stop(false); } catch (error) { void error; } surfaceBusy = false; return; }
      surfaceMic = mic;
      if (islandStopPending) { islandStopPending = false; surfaceBusy = false; islandWrite(); return; }
      var prefs = await api("/settings", { fresh: true }).catch(function () { return {}; });
      islandInsertMode = String(prefs.insert_mode || "paste");
      islandLiveInsert = Boolean(prefs.live_type) && prefs.insert_mode !== "clipboard";
      islandShowLive(""); islandLiveTimer = setInterval(islandLiveStep, 800); islandTone("start");
    } catch (error) { if (run === islandRun) islandFail("No microphone answered. Check sound settings and press Start again."); }
    surfaceBusy = false;
  }
  async function islandWrite() {
    if (!surfaceMic) { if (surfaceBusy) islandStopPending = true; return; }
    islandLiveStop(); islandLiveToken += 1;
    var seconds = surfaceMic.count ? surfaceMic.count() / 16000 : 0;
    if (seconds > 1800) { surfaceMic.stop(false); surfaceMic = null; islandFail("That is " + Math.round(seconds) + " seconds. Dictation writes up to 1800 seconds at a time."); return; }
    var wav = surfaceMic.take();
    surfaceMic.stop(false); surfaceMic = null; islandPaint("writing");
    try {
      var heard = await api("/dictate", { method: "POST", body: wav, headers: { "content-type": "audio/wav", "x-dictate-clean": islandPolish() ? "on" : "off", "x-dictate-style": islandStyle } });
      var text = String((heard && heard.text) || "").trim();
      if (!text) throw new Error("No words were heard. Try again, closer to the microphone.");
      await islandLiveWait();
      var ins = await api("/insert", { method: "POST", body: JSON.stringify({ text: text, replace: islandLiveText, double_enter: islandNewline() }) });
      islandLiveText = ""; islandLastText = text; islandShowLive(""); islandTone("done");
      var stamp = [], heardLang = heard && heard.language ? String(heard.language) : ""; if (heard && heard.blocks && heard.blocks.length > 1) stamp.push(heard.blocks.length + " blocks (" + heard.blocks.join(", ") + "s).");
      if (heard && heard.detected && heardLang) stamp.push("Detected " + heardLang + ".");
      if (heard && heard.note) stamp.push(String(heard.note));
      if (ins && ins.polished) stamp.push("Polished in " + ins.polish_ms + " ms.");
      islandSaid((islandInsertMode === "clipboard" ? "Copied. Press Ctrl+V." : "Done.") + (stamp.length ? " " + stamp.join(" ") : ""), 3200);
    } catch (error) { islandFail((error && error.message) || "That did not work."); }
  }
  function islandSheetStop() { if (islandSheetTimer) clearInterval(islandSheetTimer); islandSheetTimer = 0; }
  function islandPanel(open) {
    var pill = el("island-pill"); if (pill) pill.dataset.panel = open ? "open" : "";
    var gear = el("island-panel-toggle"); if (gear) gear.setAttribute("aria-expanded", open ? "true" : "false");
    var tone = el("island-tone-btn"); if (tone) tone.setAttribute("aria-expanded", open ? "true" : "false");
    var sheet = el("island-panel"); if (sheet) { sheet.hidden = !open; sheet.inert = !open; }
    if (open) { if (islandRest) clearTimeout(islandRest); islandRest = 0; var panelEl = el("island-panel"); if (panelEl) panelEl.scrollTop = 0; }
    else if (pill && pill.dataset.phase === "options") { if (islandRest) clearTimeout(islandRest); islandRest = setTimeout(islandHide, 25000); }
    islandHit(); setTimeout(islandHit, 280);
  }
  function islandModels(force) { var pill = el("island-pill"); var open = force === true ? true : force === false ? false : !(pill && pill.dataset.panel === "open"); islandPanel(open); }
  async function islandUndo() { var twice = Date.now() - (islandUndo.at || 0) < 1800; islandUndo.at = Date.now();
    try { await api("/undo", { method: "POST" }); if (twice) await api("/undo", { method: "POST" }); islandSaid(twice ? "Undone two." : "Undone.", 1600); } catch (error) { islandFail(twice ? "Only one dictation was left to undo." : "There is nothing to undo."); }
  }
  function islandHide() { islandSheetStop(); islandPaint("idle"); if (islandRest) clearTimeout(islandRest); islandRest = 0; clearTimeout(islandHide.timer); islandHide.timer = setTimeout(function () { var pill = el("island-pill"); if (pill && pill.dataset.phase === "idle") surfaceHide(); }, 190); }
  function islandCancel() { islandReset(); if (surfaceMic) { try { surfaceMic.stop(false); } catch (error) { void error; } surfaceMic = null; } islandHide(); }
  function islandDismiss() {
    islandReset();
    if (surfaceMic) { try { surfaceMic.stop(false); } catch (error) { void error; } surfaceMic = null; }
    if (islandRest) clearTimeout(islandRest); islandRest = 0; clearTimeout(islandHide.timer); islandSheetStop(); islandPanel(false);
    islandPaint("idle"); surfaceHide();
  }
  function islandHandsFree() { if (surfaceMic) { islandWrite(); return; } if (surfaceBusy) return; islandBegin(); }
  function islandMarkup() {
    return (
      '<div class="island-stage"><div id="island-say" class="visually-hidden" role="status" aria-live="polite"></div>' +
      '<div class="island-pop" id="island-lang-pop" role="menu" aria-label="Spoken language" hidden></div>' +
      '<div class="island-pill" id="island-pill" data-phase="idle">' +
      '<div class="island-panel" id="island-panel" role="group" aria-labelledby="island-panel-title" hidden>' +
      '<div class="island-panel-head"><span class="island-panel-title" id="island-panel-title">Dictate options</span><span class="chip-tag" id="island-stage" data-tone="beta"></span></div>' +
      '<div class="island-panel-row"><span class="island-label">Tone</span><button type="button" class="island-clear" id="island-tone-clear">As spoken</button></div>' +
      '<div class="island-tones" id="island-tones" role="group" aria-label="Tone">' +
      ISLAND_TONES.map(function (row) { return '<button type="button" class="island-tone" data-style="' + esc(row[0]) + '" aria-pressed="false"><strong>' + esc(row[1]) + "</strong><span>" + esc(row[2]) + "</span><em>" + esc(row[3]) + "</em></button>"; }).join("") +
      "</div>" +
      '<div class="island-panel-row"><span>Cleanup</span><label class="switch"><input type="checkbox" id="island-polish" aria-label="Cleanup" /><span class="switch-track"></span></label></div>' +
      '<div class="island-panel-row"><span>Press Enter twice</span><label class="switch"><input type="checkbox" id="island-newline" aria-label="Press Enter twice" /><span class="switch-track"></span></label></div>' +
      "</div>" +
      '<div class="island-block island-options">' +
      '<button class="island-start" id="island-start" aria-label="Start recording">' + icon("mic", 15) + " Start</button>" +
      '<button class="island-chip" id="island-language" aria-haspopup="menu" aria-expanded="false" title="Spoken language"><span id="island-language-name">English</span></button>' +
      '<button class="island-chip island-tone-btn" id="island-tone-btn" aria-expanded="false" title="Tone"><span id="island-tone-name">As spoken</span></button>' +
      '<button class="island-icon" id="island-panel-toggle" aria-label="Options" title="Options" aria-expanded="false" aria-controls="island-panel">' + icon("sliders", 16) + "</button></div>" +
      '<button class="island-block island-live" id="island-stop" aria-label="Stop and write" title="Stop and write"><span class="island-live-text" id="island-live-text"></span><canvas class="island-wave" id="island-wave" width="60" height="22" aria-hidden="true"></canvas></button>' +
      '<div class="island-block island-job"><span class="island-spin" aria-hidden="true"></span><span id="island-job-text">Writing</span></div>' +
      '<div class="island-block island-done">' + icon("check", 14) + '<span class="island-done-text" id="island-done-text"></span><button class="island-start" id="island-undo">Undo</button></div>' +
      '<div class="island-block island-error"><span class="island-error-text">No microphone</span></div></div></div>'
    );
  }
  function bootIsland() {
    surfaceRoot.innerHTML = islandMarkup();
    var acts = { "island-stop": islandWrite, "island-start": islandBegin, "island-language": islandLanguage, "island-panel-toggle": function () { islandModels(); }, "island-tone-btn": function () { islandModels(true); }, "island-undo": islandUndo };
    Object.keys(acts).forEach(function (id) {
      var node = el(id);
      if (node) node.addEventListener("click", function (event) { event.stopPropagation(); acts[id](); });
    });
    var tones = el("island-tones");
    if (tones) tones.addEventListener("click", function (event) { var node = event.target.closest("[data-style]"); if (node) { event.stopPropagation(); islandStyleSet(node.dataset.style); } });
    var clearTone = el("island-tone-clear");
    if (clearTone) clearTone.addEventListener("click", function (event) { event.stopPropagation(); islandStyleSet(""); });
    var langPop = el("island-lang-pop");
    if (langPop) langPop.addEventListener("click", function (event) { var item = event.target.closest("[data-lang]"); if (item) { event.stopPropagation(); islandPickLanguage(item.dataset.lang); } });
    var polish = el("island-polish"); if (polish) { polish.checked = islandPolish(); polish.addEventListener("change", function () { islandPolishSet(polish.checked); }); }
    var newline = el("island-newline"); if (newline) { newline.checked = islandNewline(); newline.addEventListener("change", function () { islandNewlineSet(newline.checked); }); }
    var badge = el("island-stage");
    if (badge) { badge.textContent = aiStage().label; badge.dataset.tone = "beta"; }
    api("/settings", { fresh: true }).then(function (prefs) {
      islandStyle = String((prefs && prefs.style) || "");
      islandLang = String((prefs && prefs.from) || "en");
      islandStyleSet(islandStyle); var name = el("island-language-name"); if (name) name.textContent = islandLangName(islandLang);
    }).catch(function () {});
    document.addEventListener("keydown", function (event) { if (event.key !== "Escape") return; event.preventDefault(); islandCancel(); });
    window.dictateReady = islandOptions;
    window.dictatePeek = function () { islandOptions(true); };
    window.dictateBegin = islandBegin;
    window.dictateHandsFree = islandHandsFree; window.dictateStop = islandWrite;
    window.dictateCancel = islandCancel; window.dictateEscape = islandCancel; window.dictateDismiss = islandDismiss;
    window.dictateResizeRecovery = function () { islandPolishSet(islandPolish()); islandPaint("idle"); };
    window.dictateReviewRecovery = function () { if (!islandLastText) return; var written = el("island-done-text"); if (written) written.textContent = islandLastText; islandPaint("done"); };
    window.dictateCopyRecovery = function () { if (islandLastText && navigator.clipboard) navigator.clipboard.writeText(islandLastText).catch(function () {}); };
  }
