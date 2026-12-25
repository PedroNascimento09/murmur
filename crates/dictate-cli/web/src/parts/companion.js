  var companionPhase = "ready", companionOpen = false, companionWorking = false, companionDrawKey = "", companionConfirm = "", companionDraft = "", companionDot = null;
  var companionCtl = null, companionRun = 0, companionReply = "Tell Murmur what to do.";
  var companionOriginal = "", companionDiffOn = false;
  var companionSession = false, companionMic = null, companionVad = null, companionUtterBusy = false, companionPaused = false, companionComputer = false;
  var companionPoll = 0, companionDoneTimer = 0, companionStartToken = 0, companionResumePending = false, companionSettle = 0, companionConfirmTimer = 0, companionStreamed = 0, companionPaintTimer = 0;
  var companionHeardAt = 0, companionLive = "";
  var companionWakeArmed = false;
  var COMPANION_LABELS = { ready: "Ready", listening: "Listening", transcribing: "Transcribing", generating: "Generating", acting: "Acting", working: "Working", done: "Done", attention: "Waiting for you", error: "Failed" };
  var COMPANION_MOODS = { ready: "neutral", listening: "neutral", transcribing: "thinking", generating: "thinking", acting: "thinking", working: "thinking", done: "happy", attention: "surprised" };
  function companionInvoke(cmd, args) {
    var invoke = surfaceInvoke();
    if (!invoke) return Promise.reject(new Error("Open this inside Murmur."));
    return invoke(cmd, args || {});
  }
  function companionOverlay(scene) {
    if (!scene) { companionInvoke("overlay_clear").catch(function () {}); return; }
    companionInvoke("overlay_show", { scene: scene }).catch(function () {});
  }
  function companionTip(observation) {
    if (!observation || !observation.message) return;
    companionOverlay({ seconds: 15, tip: true, note: { title: "Murmur tip", lines: [String(observation.message)], persist: false } });
  }
  async function writeStream(request, onToken, signal, atCursor) {
    var response = await fetch("/write", { method: "POST", headers: { "x-dictate-token": token, "content-type": "application/json" }, body: JSON.stringify({ text: request, at_cursor: Boolean(atCursor) }), signal: signal });
    if (!response.ok) throw await failureOf(response, "Murmur did not answer.");
    var reader = response.body.getReader(), decoder = new TextDecoder(), buffer = "", chunk, lines;
    for (;;) {
      chunk = await reader.read(); if (chunk.done) break;
      buffer += decoder.decode(chunk.value, { stream: true }); lines = buffer.split("\n"); buffer = lines.pop();
      for (var index = 0; index < lines.length; index += 1) {
        var line = lines[index].trim(); if (line.indexOf("data:") !== 0) continue;
        var event = JSON.parse(line.slice(5));
        if (event.token) await onToken(event.token);
        if (event.annotation) companionOverlay(event.annotation);
        if (event.observation) companionTip(event.observation);
        if (event.clear_annotations) companionOverlay(null);
        if (event.paused || event.stopped) return event;
        if (event.text) return event;
        if (event.confirm) return event;
        if (event.error) throw new Error(event.error);
      }
    }
    return {};
  }
  function companionSetPhase(phase) {
    if (companionPhase === phase) return;
    companionPhase = phase; companionHeardAt = Date.now();
    if (/attention|error/.test(phase)) companionSetOpen(true);
    companionPaint(companionPrefs());
  }
  function companionHit() { surfaceHit([el("companion-body"), el("companion-pill"), el("companion-card")]); } function companionSize(open) { companionInvoke("companion_size", { open: Boolean(open) }).catch(function () {}); }
  function companionPaintSoon() { if (companionPaintTimer) return; companionPaintTimer = setTimeout(function () { companionPaintTimer = 0; companionPaint(companionPrefs()); }, 120); }
  function companionSetOpen(open, focus) {
    companionOpen = Boolean(open);
    var wrap = el("companion-wrap"), card = el("companion-card"), body = el("companion-body");
    if (wrap) wrap.dataset.open = companionOpen ? "true" : "false";
    if (card) card.hidden = !companionOpen;
    if (body) {
      body.setAttribute("aria-expanded", companionOpen ? "true" : "false");
      body.setAttribute("aria-label", companionOpen ? "Close companion" : "Open companion");
    }
    if (companionOpen && focus === "yes") setTimeout(function () { if (document.hasFocus()) el("companion-confirm").focus(); }, 0);
    else if (companionOpen && focus) { var order = el("companion-order"); if (order) order.focus(); }
    companionSize(companionOpen); companionHit(); setTimeout(companionHit, 120);
  }
  function companionPaint(prefs) {
    var wrap = el("companion-wrap"), body = el("companion-body"), label = el("companion-status");
    var stop = el("companion-stop"), send = el("companion-send"), cardTitle = el("companion-card-title");
    var reply = el("companion-reply"), confirm = el("companion-confirm"), decline = el("companion-decline"), resume = el("companion-resume");
    var diff = el("companion-diff"), diffToggle = el("companion-diff-toggle");
    var main = el("companion-main"), key = prefs.character;
    if (body && companionDrawKey !== key) {
      if (companionDot) companionDot.destroy();
      companionDrawKey = key;
      companionDot = Dots.create(body, prefs.character);
    }
    if (companionDot) companionDot.setMood(COMPANION_MOODS[companionPhase] || "neutral");
    if (wrap) wrap.dataset.phase = companionPhase === "transcribing" ? "generating" : companionPhase; document.documentElement.dataset.companionPosition = companionPositionValue(prefs.position);
    var text = companionConfirm ? "Auto-declines in 60 s" : (COMPANION_LABELS[companionPhase] || "Ready");
    if (label) label.textContent = text; if (cardTitle) cardTitle.textContent = text; if (reply) reply.textContent = companionReply;
    if (stop) stop.hidden = !(companionWorking || companionSession);
    if (confirm) confirm.hidden = !companionConfirm; if (decline) decline.hidden = !companionConfirm; if (resume) resume.hidden = !(companionPaused && !companionConfirm && !companionWorking);
    var showDiff = Boolean(companionDraft && companionOriginal);
    if (diffToggle) { diffToggle.hidden = !showDiff; diffToggle.textContent = companionDiffOn ? "Clean" : "Diff"; }
    if (diff) { var on = showDiff && companionDiffOn; diff.hidden = !on; if (on) diff.innerHTML = companionDiffHtml(); }
    if (main) main.setAttribute("aria-label", companionWorking ? "Working" : companionSession ? "Listening" : "Open companion");
    companionHit();
  }
  function companionRefresh() {
    companionPaint(companionPrefsSave(Object.assign(companionPrefs(), { on: true })));
  }
  function wordDiff(oldText, newText) {
    var a = String(oldText || "").split(/\s+/).filter(Boolean), b = String(newText || "").split(/\s+/).filter(Boolean);
    var n = a.length, m = b.length, dp = [], i, j;
    for (i = 0; i <= n; i += 1) dp.push(new Array(m + 1).fill(0));
    for (i = n - 1; i >= 0; i -= 1) for (j = m - 1; j >= 0; j -= 1) dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    var out = []; i = 0; j = 0;
    while (i < n && j < m) { if (a[i] === b[j]) { out.push([0, a[i]]); i += 1; j += 1; } else if (dp[i + 1][j] >= dp[i][j + 1]) { out.push([-1, a[i]]); i += 1; } else { out.push([1, b[j]]); j += 1; } }
    while (i < n) out.push([-1, a[i++]]);
    while (j < m) out.push([1, b[j++]]);
    return out;
  }
  function companionDiffHtml() {
    if (!companionDraft || !companionOriginal) return "";
    return wordDiff(companionOriginal, companionDraft).map(function (part) {
      var word = esc(part[1]) + " ";
      return part[0] === -1 ? '<del class="diff-del">' + word + "</del>" : part[0] === 1 ? '<ins class="diff-ins">' + word + "</ins>" : word;
    }).join("");
  }
  function companionFold(text) { return String(text || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9\s]/g, " ").replace(/\s+/g, " ").trim(); }
  function companionStopPhrase(text) { return /^(stop listening|stop murmur|desliga o murmur|desliga a escuta|para de ouvir|deja de escuchar)$/.test(companionFold(text)); }
  function companionReplaceOrder(text) {
    var words = companionFold(text).split(/\s+/).filter(Boolean);
    if (words.length < 3 || !/^(stop|halt|detente|stopp|ferma)$/.test(words[0]) || words[1] === "listening") return "";
    return words.slice(1).join(" ");
  }
  function companionNoiseText(text) { return /^(?:(?:uh+|um+|h?m+|ah?|eh+|oh|er|mm+)\s*)+$/.test(companionFold(text)); }
  function companionHearLine(text) { return (companionWorking || companionPaused || companionConfirm ? "Listening while acting… " : "Hearing: ") + "\"" + String(text || "") + "\""; }
  function companionHearPhrase(text) { return /(ouviste|ouviu|escutaste|escutou|estas a ouvir|did you hear|hear that|o que (disse|ele disse|ela disse|disseram)|(ele|ela) disse|what did (he|she|they|it) say|what was that)/.test(companionFold(text)); }
  function companionPollStart() {
    if (companionPoll) return;
    companionPoll = setInterval(async function () {
      if (!companionWorking || companionPaused) return;
      if (companionVad && companionVad.speech) return;
      try {
        var state = await api("/agent/state"); if (!companionWorking || companionPaused || !state) return;
        var next = state.phase === "acting" ? "acting" : state.phase === "generating" ? "generating" : "";
        if (next) { var line = next === "acting" ? "Acting: " + (state.detail || "…") : "Thinking…"; if (next === "generating" && companionStreamed) line = companionReply; if (companionReply !== line) { companionReply = line; companionPaint(companionPrefs()); } if (companionPhase === "generating" || companionPhase === "acting" || companionPhase === "working") companionSetPhase(next); }
      } catch (error) { void error; } }, 70);
  }
  function companionPollStop() { if (companionPoll) clearInterval(companionPoll); companionPoll = 0; }
  function companionContinueTurn() {
    if (!companionSession) return;
    if (companionWorking) { companionResumePending = true; return; }
    companionResumePending = false; clearTimeout(companionDoneTimer); companionDoneTimer = 0; companionTurn("Continue.", true);
  }
  function companionReflexApply(answer) {
    if (!answer) return;
    if (answer.action === "clear_annotations") { companionOverlay(null); return; }
    if (answer.action === "stop") { companionPaused = false; companionReply = "Stopped."; companionSetPhase("done"); if (companionSession) companionSettleTurn("done"); return; }
    if (answer.action === "pause") { companionPaused = true; companionReply = "Paused. Say continue or a rule."; if (answer.state && answer.state.status === "paused") companionSetPhase("attention"); else { companionSetPhase("listening"); companionPaint(companionPrefs()); } return; }
    if (answer.action === "key" || answer.action === "undo_task" || answer.action === "click" || answer.action === "type") { if (answer.text) { companionReply = answer.text; companionPaint(companionPrefs()); } return; }
    if (answer.action === "reset_memory") { companionOverlay(null); companionReply = answer.text || "Memory cleared."; companionPaint(companionPrefs()); return; }
    if (answer.action === "resume" || answer.action === "rule") {
      if (answer.continue) { companionContinueTurn(); return; }
      if (answer.action === "rule") { companionReply = answer.added === false ? "Rule already saved." : "Rule added."; if (answer.state && answer.state.status === "paused") { companionPaused = true; companionSetPhase("attention"); } companionPaint(companionPrefs()); }
    }
  }
  function companionSettleTurn(kind) {
    if (!companionSession || companionWorking) return;
    if (companionResumePending) {
      companionResumePending = false;
      setTimeout(function () { if (companionSession && !companionWorking) companionTurn("Continue.", true); }, 120);
      return;
    }
    var token = ++companionSettle;
    clearTimeout(companionDoneTimer);
    var delay = kind === "error" ? 2200 : kind === "attention" ? 4000 : kind === "done" ? 1400 : 700;
    companionDoneTimer = setTimeout(function () {
      if (token !== companionSettle || !companionSession || companionWorking) return;
      if (!companionConfirm && !companionDraft && !companionPaused) companionReply = "Listening…";
      companionSetPhase("listening");
      companionPaint(companionPrefs());
    }, delay);
  }
  async function companionTurn(text, continuous) {
    var order = String(text || "").trim();
    if (!order || companionWorking) return false;
    companionWorking = true; companionPaused = false; companionStreamed = 0; clearTimeout(companionConfirmTimer); companionConfirm = ""; companionDraft = "";
    var run = ++companionRun;
    companionCtl = new AbortController(); companionSettle += 1;
    clearTimeout(companionDoneTimer); companionDoneTimer = 0;
    companionPhase = continuous ? "generating" : "working"; companionReply = "Working…"; companionPaint(companionPrefs());
    companionPollStart();
    var made = "", kind = "error";
    try {
      var answer = await writeStream(order, function (token) {
        if (run !== companionRun) return;
        made += token; companionReply = made;
        if (!continuous) companionPaint(companionPrefs());
        else { companionStreamed += 1; companionPaintSoon(); }
      }, companionCtl.signal, continuous);
      if (run !== companionRun) return false;
      if (answer && answer.confirm) { companionConfirm = answer.confirm; companionConfirmStart(); companionPhase = "attention"; companionReply = answer.confirm; companionSetOpen(true, "yes"); kind = "attention"; }
      else if (answer && answer.draft) { companionDraft = answer.text || made; companionOriginal = order; companionDiffOn = false; companionConfirm = "Insert this draft at the cursor?"; companionConfirmStart(); companionPhase = "attention"; companionReply = companionDraft; companionSetOpen(true, "yes"); kind = "attention"; }
      else if (answer && answer.paused) { companionPaused = true; companionPhase = "attention"; companionReply = "Paused. Say continue or a rule."; companionSetOpen(true); kind = "attention"; }
      else if (answer && answer.stopped) { companionPhase = "done"; companionReply = "Stopped."; kind = "done"; }
      else if (answer && answer.text) { companionPhase = "done"; companionReply = answer.text; kind = "done"; }
      else if (made.trim()) { companionPhase = "done"; companionReply = made; kind = "done"; }
      else { companionPhase = "error"; companionReply = "No answer."; kind = "error"; }
    } catch (error) {
      if (run !== companionRun) return false;
      if (error && error.name === "AbortError") { companionPhase = "ready"; companionReply = "Stopped."; kind = "ready"; }
      else { companionPhase = "error"; companionReply = (error && error.message) || "That did not work."; companionSetOpen(true); kind = "error"; }
    }
    if (run !== companionRun) return false;
    companionWorking = false; companionCtl = null;
    companionPollStop();
    companionPaint(companionPrefs());
    if (continuous && companionSession) companionSettleTurn(kind);
    return true;
  }
  function companionOrder(text) { return companionTurn(text, false); }
  async function companionOrderSend(text) {
    var order = String(text || "").trim(), rest, answer, decision; if (!order) return;
    if (companionStopPhrase(order)) { companionClose(); return; }
    if (!companionWorking && !companionPaused && !companionConfirm) { if (!companionSession) { companionOrder(order); return; } answer = await api("/reflex", { method: "POST", body: JSON.stringify({ text: order, commit: false }) }).catch(function () { return null; }); if (answer && answer.action && answer.action !== "none") { companionReflexApply(answer); return; } companionTurn(order, true); return; }
    if ((rest = companionReplaceOrder(order))) {
      decision = await api("/decide", { method: "POST", body: JSON.stringify({ text: rest }) }).catch(function () { return null; });
      if (decision && decision.in_call_blocked) { companionReply = "A call is in front, so Murmur refuses orders until the call ends."; companionPaint(companionPrefs()); return; } companionStop(); companionTurn(rest, true); return;
    }
    answer = await api("/reflex", { method: "POST", body: JSON.stringify({ text: order, commit: true }) }).catch(function (error) { return error && error.status === 409 ? { action: "blocked", error: error.message } : null; });
    if (answer && answer.action && answer.action !== "none" && answer.action !== "blocked") { companionReflexApply(answer); return; }
    companionReply = !answer ? "That change did not reach Murmur. Check the app." : answer.action === "blocked" ? (answer.error || "Murmur refuses orders now.") : "Murmur has no task to change now."; companionPaint(companionPrefs());
  }
  async   function companionWakeText(text) {
    var folded = companionFold(text);
    var phrases = ["hey murmur", "oi murmur", "ola murmur", "murmur"];
    var hit = phrases.filter(function (phrase) { return folded === phrase || folded.indexOf(phrase + " ") === 0; })[0];
    if (!hit) return null;
    return String(text).trim().replace(/^(hey|oi|ola|murmur)\s+/i, "").replace(/^murmur[,.!?]?\s*/i, "").trim();
  }
  function companionWakeOn() { return companionPrefs().wake === true; }
  async function companionListenStart() {
    if (companionSession) return;
    companionStartToken += 1; var tokenRun = companionStartToken;
    companionSession = true; companionConfirm = ""; companionPaused = false; companionResumePending = false; companionUtterBusy = false; companionComputer = false;
    companionSettle += 1;
    clearTimeout(companionDoneTimer); companionDoneTimer = 0; companionNoiseFloor = 0; companionVadReset();
    companionWakeArmed = companionWakeOn();
    companionReply = companionWakeArmed ? "Say 'Hey Murmur'…" : "Listening…";
    companionSetPhase("listening");
    api("/write/prepare", { method: "POST" }).catch(function () {});
    try {
      var mic = await surfaceListen(0, function () {}, true, companionVadBlock, true);
      if (!companionSession || tokenRun !== companionStartToken) { try { mic.stop(false); } catch (error) { void error; } return; }
      companionMic = mic;
    } catch (error) {
      if (tokenRun !== companionStartToken) return;
      companionSession = false; companionReply = "No microphone. Check sound."; companionSetPhase("error");
      clearTimeout(companionDoneTimer);
      companionDoneTimer = setTimeout(function () { if (companionPhase === "error" && !companionWorking) { companionReply = "No microphone. Check sound."; companionSetPhase("ready"); } }, 4000);
    }
  }
  function companionStopSession() {
    companionWakeArmed = false;
    var hadTask = companionWorking || companionComputer || companionConfirm || companionPaused || /attention|error/.test(companionPhase);
    companionSession = false; companionPaused = false; companionComputer = false;
    companionStartToken += 1; companionResumePending = false; companionUtterBusy = false;
    companionPollStop();
    clearTimeout(companionDoneTimer); companionDoneTimer = 0;
    companionSettle += 1;
    companionVadReset();
    if (companionMic) { try { companionMic.stop(false); } catch (error) { void error; } companionMic = null; }
    if (hadTask) {
      companionRun += 1;
      if (companionCtl) { try { companionCtl.abort(); } catch (error) { void error; } companionCtl = null; }
      companionWorking = false;
      api("/agent/stop", { method: "POST", body: "{}" }).catch(function () {});
    }
    clearTimeout(companionConfirmTimer); companionConfirm = ""; companionDraft = "";
    companionPhase = "ready"; companionReply = "Tell Murmur what to do.";
    companionSetOpen(false);
    companionPaint(companionPrefs());
  }
  function companionClose() { companionStopSession(); companionPrefsSave(Object.assign(companionPrefs(), { on: false })); companionInvoke("hide_companion").catch(function () {}); }
  function companionStop() {
    if (companionWorking || companionPaused || companionConfirm) { companionRun += 1; if (companionCtl) { try { companionCtl.abort(); } catch (error) { void error; } }
      companionCtl = null; companionWorking = false; companionPaused = false; companionResumePending = false; companionSettle += 1;
      clearTimeout(companionDoneTimer); companionDoneTimer = 0; clearTimeout(companionConfirmTimer); companionConfirm = ""; companionDraft = "";
      companionPollStop(); api("/agent/stop", { method: "POST", body: "{}" }).catch(function () {});
      companionPhase = companionSession ? "listening" : "ready"; companionReply = companionSession ? "Stopped. Listening…" : "Stopped.";
      companionPaint(companionPrefs()); if (companionSession) companionSettleTurn("done"); return;
    }
    if (companionSession) companionClose();
  }
  function companionResumeAct() { if (!companionSession || companionWorking) return; companionPaused = false; companionConfirm = ""; companionDraft = ""; clearTimeout(companionConfirmTimer); companionContinueTurn(); }
  function companionConfirmStart() { clearTimeout(companionConfirmTimer); companionConfirmTimer = setTimeout(() => companionConfirmAct(false), 60000); }
  async function companionConfirmAct(yes) {
    if (!companionConfirm) return;
    clearTimeout(companionConfirmTimer); companionConfirm = ""; var draft = companionDraft; companionDraft = ""; companionOriginal = ""; companionDiffOn = false;
    if (draft) { companionPhase = yes ? "done" : "ready"; companionReply = yes ? "Inserting…" : "Draft kept. Nothing typed."; companionPaint(companionPrefs()); if (yes) { try { await api("/insert", { method: "POST", body: JSON.stringify({ text: draft }) }); companionReply = "Inserted at the cursor."; } catch (error) { companionPhase = "error"; companionReply = (error && error.message) || "That did not work."; } companionPaint(companionPrefs()); } if (companionSession) companionSettleTurn(companionPhase); return; }
    companionPhase = companionSession ? "generating" : "working"; companionReply = yes ? "Confirming…" : "Declining…"; companionPaint(companionPrefs());
    try {
      var reply = await api(yes ? "/write/confirm" : "/write/decline", { method: "POST", body: "{}" });
      companionPhase = yes ? "done" : "ready"; companionReply = (reply && reply.text) || (yes ? "Done." : "Nothing was pressed.");
      if (yes && reply && reply.resume) { companionPaint(companionPrefs()); await companionTurn("Continue.", companionSession); return; }
    } catch (error) { companionPhase = "error"; companionReply = (error && error.message) || "That did not work."; }
    companionPaint(companionPrefs());
    if (companionSession) companionSettleTurn(companionPhase);
  }
  function companionCustomize() { companionSetOpen(false); companionInvoke("open_settings", { page: "companion" }).catch(function () {}); }
  function bootCompanion() {
    surfaceRoot.innerHTML =
      '<div class="companion-window"><div class="companion-wrap" id="companion-wrap" data-phase="ready" data-open="false">' +
      '<button type="button" class="companion-body" id="companion-body" aria-label="Open companion card" aria-expanded="false" aria-controls="companion-card"></button>' +
      '<div class="companion-status" id="companion-pill"><button type="button" class="companion-status-main" id="companion-main"><span class="companion-live" aria-hidden="true"></span><span id="companion-status" role="status">Ready</span></button>' +
      '<button type="button" class="companion-stop" id="companion-stop" aria-label="Stop" title="Stop" hidden>' + icon("stop", 11) + "</button></div>" +
      '<section class="companion-card" id="companion-card" aria-label="Companion card" hidden>' +
      '<div class="companion-card-head"><span class="companion-live" aria-hidden="true"></span><strong id="companion-card-title">Ready</strong><span class="companion-tag">Agent</span></div>' +
      '<p class="companion-reply" id="companion-reply" role="status">Tell Murmur what to do.</p>' +
      '<div class="companion-diff" id="companion-diff" hidden></div>' +
      '<button type="button" class="companion-decision" id="companion-diff-toggle" hidden>Diff</button>' +
      '<button type="button" class="companion-decision companion-decision-yes" id="companion-confirm" hidden>Confirm</button><button type="button" class="companion-decision" id="companion-decline" hidden>Decline</button>' + '<button type="button" class="companion-decision companion-decision-yes" id="companion-resume" hidden>Continue</button>' +
      '<form class="companion-form" id="companion-form"><input id="companion-order" type="text" placeholder="Give Murmur an order or a change…" aria-label="Order Murmur or change the task" autocomplete="off" />' +
      '<button type="submit" class="companion-send" id="companion-send" aria-label="Send order" title="Send order">' + icon("arrow", 13) + "</button></form>" +
      '<div class="companion-links"><span class="spacer"></span>' +
      '<button type="button" class="companion-link" id="companion-customize">Customize</button><button type="button" class="companion-link" id="companion-hide">Hide</button></div>' +
      "</section></div></div>";
    companionPaint(companionPrefs());
    function on(id, fn) {
      var node = el(id);
      if (node) node.addEventListener("click", function (event) { event.stopPropagation(); fn(); });
    }
    on("companion-body", function () { companionSetOpen(!companionOpen, true); });
    on("companion-main", function () { companionSetOpen(!companionOpen, true); });
    on("companion-stop", companionStop);
    on("companion-diff-toggle", function () { companionDiffOn = !companionDiffOn; companionPaint(companionPrefs()); });
    on("companion-confirm", function () { companionConfirmAct(true); });
    on("companion-decline", function () { companionConfirmAct(false); }); on("companion-resume", companionResumeAct);
    on("companion-customize", companionCustomize);
    on("companion-hide", companionClose);
    ["companion-body", "companion-main"].forEach(function (id) {
      var node = el(id);
      if (node) node.addEventListener("dblclick", function (event) { event.preventDefault(); event.stopPropagation(); companionClose(); });
    });
    var form = el("companion-form"), input = el("companion-order");
    if (form && input) form.addEventListener("submit", function (event) {
      event.preventDefault();
      var text = input.value.trim();
      if (!text) return;
      input.value = "";
      companionOrderSend(text);
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && companionOpen) { event.stopPropagation(); companionSetOpen(false); }
    });
    var active = companionPrefsSave(Object.assign(companionPrefs(), { on: true }));
    companionPaint(active);
    window.addEventListener("resize", companionHit); window.dictateCompanionRefresh = companionRefresh;
    window.dictateCompanionListen = companionListenStart;
    window.dictateCompanionStop = companionStopSession; window.dictateCompanionHalt = companionStop;
  }
