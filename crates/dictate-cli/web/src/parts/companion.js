  var companionPhase = "ready", companionOpen = false, companionWorking = false, companionDrawKey = "", companionConfirm = "", companionDraft = "", companionDot = null;
  var companionCtl = null, companionRun = 0, companionReply = "Tell Murmur what to do.";
  var companionSession = false, companionMic = null, companionVad = null, companionUtterBusy = false, companionPaused = false, companionComputer = false, companionSpeaking = false, companionVoiceTimer = 0, companionNoiseFloor = 0;
  var companionPoll = 0, companionDoneTimer = 0, companionStartToken = 0, companionResumePending = false, companionSettle = 0, companionConfirmTimer = 0, companionStreamed = 0, companionPaintTimer = 0;
  var COMPANION_LABELS = { ready: "Ready", listening: "Listening", generating: "Generating", acting: "Acting", working: "Working", done: "Done", attention: "Waiting for you", error: "Failed" };
  var COMPANION_MOODS = { ready: "neutral", listening: "neutral", generating: "thinking", acting: "thinking", working: "thinking", done: "happy", attention: "surprised" };
  function companionVadGates(vad) { var f = vad.floor || 0; return { idle: Math.max(0.018, Math.min(0.12, f * 3 + 0.018)), busy: Math.max(0.04, Math.min(0.16, f * 4 + 0.03)), hot: Math.max(0.16, Math.min(0.35, f * 5 + 0.14)) }; }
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
    companionPhase = phase;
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
    if (companionOpen && focus) { var order = el("companion-order"); if (order) order.focus(); }
    companionSize(companionOpen); companionHit(); setTimeout(companionHit, 120);
  }
  function companionPaint(prefs) {
    var wrap = el("companion-wrap"), body = el("companion-body"), label = el("companion-status");
    var stop = el("companion-stop"), send = el("companion-send"), cardTitle = el("companion-card-title");
    var reply = el("companion-reply"), confirm = el("companion-confirm"), decline = el("companion-decline");
    var main = el("companion-main"), key = prefs.character;
    if (body && companionDrawKey !== key) {
      if (companionDot) companionDot.destroy();
      companionDrawKey = key;
      companionDot = Dots.create(body, prefs.character);
    }
    if (companionDot) companionDot.setMood(COMPANION_MOODS[companionPhase] || "neutral");
    if (wrap) wrap.dataset.phase = companionPhase; document.documentElement.dataset.companionPosition = companionPositionValue(prefs.position);
    var text = companionConfirm ? "Declines on its own in 20 s" : (COMPANION_LABELS[companionPhase] || "Ready");
    if (label) label.textContent = text;
    if (cardTitle) cardTitle.textContent = text;
    if (reply) reply.textContent = companionReply;
    if (stop) stop.hidden = !(companionWorking || companionSession);
    if (send) send.disabled = companionWorking;
    if (confirm) confirm.hidden = !companionConfirm;
    if (decline) decline.hidden = !companionConfirm;
    if (main) main.setAttribute("aria-label", companionWorking ? "Working" : companionSession ? "Listening" : "Open companion");
    companionHit();
  }
  function companionRefresh() {
    companionPaint(companionPrefsSave(Object.assign(companionPrefs(), { on: true })));
  }
  function companionFold(text) { return String(text || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9\s]/g, " ").replace(/\s+/g, " ").trim(); }
  function companionStopPhrase(text) { return /^(stop listening|stop murmur|desliga o murmur|desliga a escuta|para de ouvir|deja de escuchar)$/.test(companionFold(text)); }
  function companionNoiseText(text) { return /^(?:(?:uh+|um+|h?m+|ah?|eh+|oh|er|mm+)\s*)+$/.test(companionFold(text)); }
  function companionHearPhrase(text) { return /(ouviste|ouviu|escutaste|escutou|estas a ouvir|did you hear|hear that|o que (disse|ele disse|ela disse|disseram)|(ele|ela) disse|what did (he|she|they|it) say|what was that)/.test(companionFold(text)); }
  function companionPollStart() {
    if (companionPoll) return;
    companionPoll = setInterval(async function () {
      if (!companionWorking || companionPaused || !companionSession) return;
      try {
        var state = await api("/agent/state"); if (!companionWorking || companionPaused || !companionSession || !state) return;
        var next = state.phase === "acting" ? "acting" : state.phase === "generating" ? "generating" : "";
        if (next) { var line = next === "acting" ? "Acting: " + (state.detail || "…") : "Thinking…"; if (next === "generating" && companionStreamed) line = companionReply; if (companionReply !== line) { companionReply = line; companionPaint(companionPrefs()); } if (companionPhase === "generating" || companionPhase === "acting") companionSetPhase(next); }
      } catch (error) { void error; } }, 70);
  }
  function companionPollStop() { if (companionPoll) clearInterval(companionPoll); companionPoll = 0; }
  function companionVadReset() { companionVad = { pre: [], preN: 0, blocks: [], samples: 0, speech: false, silence: 0, voiced: 0, voiceMs: 0, active: false, fresh: [], heardDone: "", partText: "", partAt: 0, partBusy: false, consumed: false, cal: [], calMs: companionNoiseFloor ? 400 : 0, floor: companionNoiseFloor }; }
  companionVadReset();
  function companionPeak(block) { var peak = 0; for (var index = 0; index < block.length; index += 1) { var value = Math.abs(block[index]); if (value > peak) peak = value; } return peak; }
  function companionVadBlock(block) {
    if (!companionSession || !companionVad || companionComputer) return;
    var vad = companionVad, peak = companionPeak(block), ms = block.length / 16, busy = companionWorking || companionPaused, hot = companionSpeaking, gates = companionVadGates(vad);
    if (vad.calMs < 400) { vad.cal.push(peak); vad.calMs += ms; if (vad.calMs >= 400) { var sorted = vad.cal.slice().sort(function (a, b) { return a - b; }); companionNoiseFloor = sorted[Math.floor(sorted.length * 0.25)] || 0; vad.floor = companionNoiseFloor; } return; }
    if (!vad.speech) {
      vad.pre.push(block); vad.preN += block.length;
      while (vad.preN > 5600 && vad.pre.length) { vad.preN -= vad.pre[0].length; vad.pre.shift(); }
      if (peak >= (hot ? gates.hot : busy ? gates.busy : gates.idle)) vad.voiced += ms; else vad.voiced = Math.max(0, vad.voiced - ms * 2);
      if (vad.voiced >= (hot || busy ? 180 : 120)) { vad.speech = true; vad.active = busy; vad.blocks = vad.pre.slice(); vad.samples = vad.preN; vad.silence = 0; vad.voiceMs = vad.voiced; if (hot) companionSpeaking = false; api("/voice/stop", { method: "POST" }).catch(function () {}); }
      return;
    }
    vad.blocks.push(block); vad.samples += block.length; vad.fresh.push(block);
    if (peak >= (companionSpeaking ? gates.hot : vad.active ? gates.busy : gates.idle)) { vad.silence = 0; vad.voiceMs += ms; } else vad.silence += ms;
    var now = Date.now(); if (!vad.consumed && !vad.partBusy && now - vad.partAt >= 450 && vad.samples >= 1600) { vad.partAt = now; companionPartial(vad); }
    if (vad.silence >= (vad.partText ? 650 : 1000) || vad.samples >= (vad.active ? 16000 * 20 : 16000 * 30)) companionVadCommit();
  }
  async function companionPartial(vad) {
    if (!vad || !vad.fresh.length) return;
    vad.partBusy = true; var batch = vad.fresh; vad.fresh = [];
    // The streaming engine keeps its own audio buffer, so send only the new blocks.
    try {
      var total = 0, at = 0; batch.forEach(function (part) { total += part.length; });
      var samples = new Float32Array(total); batch.forEach(function (part) { samples.set(part, at); at += part.length; });
      var heard = await api("/live/captions", { method: "POST", body: wavBytes(samples, 16000), headers: { "content-type": "audio/wav", "x-dictate-window": "1.0" } });
      if (!companionSession || companionVad !== vad || !vad.speech || vad.consumed) return;
      var done = vad.heardDone, stable = "", partial = "";
      ((heard && heard.pieces) || []).forEach(function (piece) {
        var row = String((piece && piece.text) || "").trim(); if (!row) return;
        if (piece.state === "final") { done = done ? done + " " + row : row; stable = ""; partial = ""; } else if (piece.state === "stable") stable = stable ? stable + " " + row : row; else partial = row;
      });
      vad.heardDone = done;
      var folded = companionFold([done, partial || stable].filter(Boolean).join(" "));
      if (!folded || folded === vad.partText) return;
      vad.partText = folded;
      var answer = await api("/reflex", { method: "POST", body: JSON.stringify({ text: folded, detected_ms: Date.now(), commit: false }) }).catch(function () { return null; });
      if (!companionSession || companionVad !== vad || !vad.speech || vad.consumed) return;
      if (answer && answer.action && answer.action !== "none") { vad.consumed = true; companionReflexApply(answer); companionVadReset(); }
    } catch (error) { void error; } finally { vad.partBusy = false; }
  }
  function companionVadCommit() {
    var vad = companionVad, blocks = vad.blocks, total = vad.samples, voiceMs = vad.voiceMs, reflex = companionWorking || companionPaused;
    companionVadReset();
    if (!companionSession || !total || voiceMs < 90 || companionUtterBusy) return;
    var samples = new Float32Array(total), at = 0; blocks.forEach(function (part) { samples.set(part, at); at += part.length; });
    if (!reflex) { companionReply = "Working…"; companionSetPhase("generating"); }
    companionHandleUtterance(wavBytes(samples, 16000), reflex, voiceMs, Date.now());
  }
  async function companionHandleUtterance(wav, reflex, voiceMs, heardAt) {
    companionUtterBusy = true; var tokenRun = companionStartToken, run = companionRun;
    if (!reflex) api("/dictate/begin", { method: "POST" }).catch(function () {});
    try {
      var heard = await api("/dictate", { method: "POST", body: wav, headers: { "content-type": "audio/wav", "x-dictate-clean": "off" } });
      if (!companionSession || tokenRun !== companionStartToken || run !== companionRun) return;
      var text = String((heard && heard.text) || "").trim();
      if (!text || companionNoiseText(text)) {
        if (!reflex && !companionWorking) { companionReply = "Listening…"; companionSetPhase("listening"); }
        return;
      }
      if (companionStopPhrase(text)) { companionClose(); return; }
      if (!reflex && companionHearPhrase(text)) { await companionComputerTurn(text, tokenRun); return; }
      if (reflex) { await companionReflexText(text, heardAt, voiceMs); return; }
      companionTurn(text, true);
    } catch (error) {
      if (companionSession && tokenRun === companionStartToken && !reflex && !companionWorking) {
        companionReply = (error && error.message) || "That did not work.";
        companionSetPhase("error");
        companionSettleTurn("error");
      }
    } finally {
      if (tokenRun === companionStartToken) companionUtterBusy = false;
    }
  }
  async function companionComputerTurn(trigger, tokenRun) {
    companionComputer = true; clearTimeout(companionDoneTimer); companionSettle += 1;
    companionPhase = "working"; companionReply = "Listening to computer…"; companionPaint(companionPrefs());
    var heard = "", failed = "";
    try {
      companionCtl = new AbortController();
      var response = await fetch("/computer/listen", { method: "POST", headers: { "x-dictate-token": token, "content-type": "application/json" }, body: JSON.stringify({ max_ms: 12000 }), signal: companionCtl.signal });
      if (!response.ok) throw new Error((await failureOf(response, "Could not listen.")) || "Could not listen.");
      var data = await response.json();
      if (!data || !data.heard || !data.audio) {
        companionComputer = false; companionCtl = null;
        if (companionSession && tokenRun === companionStartToken) { companionReply = "I did not hear the computer."; companionSetPhase("done"); companionSettleTurn("done"); }
        return;
      }
      var raw = atob(data.audio), bytes = new Uint8Array(raw.length); for (var index = 0; index < raw.length; index += 1) bytes[index] = raw.charCodeAt(index);
      heard = String((await api("/dictate", { method: "POST", body: new Blob([bytes], { type: "audio/wav" }), headers: { "content-type": "audio/wav", "x-dictate-clean": "off" } })).text || "").trim();
    } catch (error) {
      if (error && error.name === "AbortError") return;
      failed = (error && error.message) || "That did not work.";
    } finally { companionCtl = null; companionComputer = false; }
    if (!companionSession || tokenRun !== companionStartToken) return;
    if (failed) { companionReply = failed; companionSetPhase("error"); companionSettleTurn("error"); return; }
    if (!heard) { companionReply = "No computer audio."; companionSetPhase("done"); companionSettleTurn("done"); return; }
    var pt = /(ouv|escut|diss|estas)/.test(companionFold(trigger));
    companionReply = (pt ? "Ouvi no computador: \"" : "I heard: \"") + heard + "\""; companionSetPhase("done"); companionSettleTurn("done");
  }
  async function companionReflexText(text, heardAt, voiceMs) {
    var answer = await api("/reflex", { method: "POST", body: JSON.stringify({ text: text, detected_ms: heardAt, commit: false }) }).catch(function () { return null; });
    if (!companionSession) return;
    if (answer && answer.action && answer.action !== "none") { companionReflexApply(answer); return; }
    var folded = companionFold(text), words = folded.split(/\s+/).filter(Boolean);
    if (voiceMs < 450 || words.length < 2 || (words.length < 3 && !/^(regra|rule|lembra)\b/.test(folded))) return;
    var full = await api("/reflex", { method: "POST", body: JSON.stringify({ text: text, detected_ms: heardAt, commit: true }) }).catch(function () { return null; });
    if (companionSession && full) companionReflexApply(full);
  }
  function companionContinueTurn() {
    if (!companionSession) return;
    if (companionWorking) { companionResumePending = true; return; }
    companionResumePending = false; clearTimeout(companionDoneTimer); companionDoneTimer = 0; companionTurn("Continue.", true);
  }
  function companionReflexApply(answer) {
    if (!answer) return;
    if (answer.action === "clear_annotations") { companionOverlay(null); return; }
    if (answer.action === "stop") { companionPaused = false; companionReply = "Stopped."; companionSetPhase("done"); if (companionSession) companionSettleTurn("done"); return; }
    if (answer.action === "pause") { companionPaused = true; companionReply = "Paused. Say continue or a rule."; companionSetPhase("listening"); companionPaint(companionPrefs()); return; }
    if (answer.action === "key" || answer.action === "undo_task") { if (answer.text) { companionReply = answer.text; companionPaint(companionPrefs()); } return; }
    if (answer.action === "resume" || answer.action === "rule") {
      if (answer.continue) { companionContinueTurn(); return; }
      if (answer.action === "rule") { companionReply = answer.added === false ? "Rule already saved." : "Rule added."; companionPaint(companionPrefs()); }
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
    if (continuous) companionPollStart();
    var made = "", kind = "error";
    try {
      var answer = await writeStream(order, function (token) {
        if (run !== companionRun) return;
        made += token; companionReply = made;
        if (!continuous) companionPaint(companionPrefs());
        else { companionStreamed += 1; companionPaintSoon(); }
      }, companionCtl.signal, continuous);
      if (run !== companionRun) return false;
      if (answer && answer.confirm) { companionConfirm = answer.confirm; companionConfirmStart(); companionPhase = "attention"; companionReply = answer.confirm; companionSetOpen(true); kind = "attention"; }
      else if (answer && answer.draft) { companionDraft = answer.text || made; companionConfirm = "Insert this draft at the cursor?"; companionConfirmStart(); companionPhase = "attention"; companionReply = companionDraft; companionSetOpen(true); kind = "attention"; }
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
  async function companionListenStart() {
    if (companionSession) return;
    companionStartToken += 1; var tokenRun = companionStartToken;
    companionSession = true; companionConfirm = ""; companionPaused = false; companionResumePending = false; companionUtterBusy = false; companionComputer = false; companionSpeaking = false;
    if (!companionVoiceTimer) companionVoiceTimer = setInterval(async function () { if (!companionSession) return; var voice = await api("/voice/state").catch(function () { return null; }); if (companionSession) companionSpeaking = Boolean(voice && voice.speaking); }, 220);
    companionSettle += 1;
    clearTimeout(companionDoneTimer); companionDoneTimer = 0; companionNoiseFloor = 0; companionVadReset();
    companionReply = "Listening…";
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
    var hadTask = companionWorking || companionComputer || companionConfirm || companionPaused || /attention|error/.test(companionPhase);
    companionSession = false; companionPaused = false; companionComputer = false; companionSpeaking = false;
    if (companionVoiceTimer) clearInterval(companionVoiceTimer); companionVoiceTimer = 0;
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
    if (companionWorking) { companionRun += 1; if (companionCtl) { try { companionCtl.abort(); } catch (error) { void error; } }
      companionCtl = null; companionWorking = false; companionPaused = false; companionSettle += 1;
      clearTimeout(companionDoneTimer); companionDoneTimer = 0; clearTimeout(companionConfirmTimer); companionConfirm = ""; companionDraft = "";
      companionPollStop(); api("/agent/stop", { method: "POST", body: "{}" }).catch(function () {});
      companionPhase = companionSession ? "listening" : "ready"; companionReply = companionSession ? "Stopped. Listening…" : "Stopped.";
      companionPaint(companionPrefs()); if (companionSession) companionSettleTurn("done"); return;
    }
    if (companionSession) companionClose();
  }
  function companionConfirmStart() { clearTimeout(companionConfirmTimer); companionConfirmTimer = setTimeout(() => companionConfirmAct(false), 20000); }
  async function companionConfirmAct(yes) {
    if (!companionConfirm) return;
    clearTimeout(companionConfirmTimer); companionConfirm = ""; var draft = companionDraft; companionDraft = "";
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
      '<div class="companion-status" id="companion-pill"><button type="button" class="companion-status-main" id="companion-main"><span class="companion-live" aria-hidden="true"></span><span id="companion-status">Ready</span></button>' +
      '<button type="button" class="companion-stop" id="companion-stop" aria-label="Stop" title="Stop" hidden>' + icon("stop", 11) + "</button></div>" +
      '<section class="companion-card" id="companion-card" aria-label="Companion card" hidden>' +
      '<div class="companion-card-head"><span class="companion-live" aria-hidden="true"></span><strong id="companion-card-title">Ready</strong><span class="companion-tag">Agent</span></div>' +
      '<p class="companion-reply" id="companion-reply">Tell Murmur what to do.</p>' +
      '<button type="button" class="companion-decision companion-decision-yes" id="companion-confirm" hidden>Confirm</button><button type="button" class="companion-decision" id="companion-decline" hidden>Decline</button>' +
      '<form class="companion-form" id="companion-form"><input id="companion-order" type="text" placeholder="Give Murmur an order…" aria-label="Order Murmur" autocomplete="off" />' +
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
    on("companion-confirm", function () { companionConfirmAct(true); });
    on("companion-decline", function () { companionConfirmAct(false); });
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
      if (!text || companionWorking) return;
      input.value = "";
      companionOrder(text);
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
