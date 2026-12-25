  var companionNoiseFloor = 0, companionVad = null;
  function companionVadGates(vad) { var f = vad.floor || 0; return { idle: Math.max(0.018, Math.min(0.12, f * 3 + 0.018)), busy: Math.max(0.04, Math.min(0.16, f * 4 + 0.03)) }; }
  function companionVadReset() { companionLive = ""; companionVad = { pre: [], preN: 0, blocks: [], samples: 0, speech: false, silence: 0, voiced: 0, voiceMs: 0, active: false, fresh: [], heardDone: "", partText: "", partAt: 0, partBusy: false, consumed: false, cal: [], calMs: companionNoiseFloor ? 400 : 0, floor: companionNoiseFloor }; }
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
      if (companionWakeArmed && !reflex) {
        var woken = companionWakeText(text);
        if (woken === null) { companionReply = "Say 'Hey Murmur'…"; companionSetPhase("listening"); return; }
        companionWakeArmed = false;
        if (!woken) { companionReply = "Listening…"; companionSetPhase("listening"); return; }
        text = woken;
      }
      if (companionStopPhrase(text)) { companionClose(); return; }
      if (!reflex && companionHearPhrase(text)) { await companionComputerTurn(text, tokenRun); return; }
      if (reflex && !companionConfirm && companionWorking) {
        var rest = companionReplaceOrder(text);
        if (rest) {
          var decision = await api("/decide", { method: "POST", body: JSON.stringify({ text: rest }) }).catch(function () { return null; });
          if (!(decision && decision.in_call_blocked)) { companionStop(); companionTurn(rest, true); return; }
        }
      }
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
  companionVadReset();
  function companionPeak(block) { var peak = 0; for (var index = 0; index < block.length; index += 1) { var value = Math.abs(block[index]); if (value > peak) peak = value; } return peak; }
  function companionVadBlock(block) {
    if (!companionSession || !companionVad || companionComputer) return;
    if (!companionWorking && Date.now() - companionHeardAt > 6e5) { companionClose(); return; }
    var vad = companionVad, peak = companionPeak(block), ms = block.length / 16, busy = companionWorking || companionPaused, gates = companionVadGates(vad);
    if (vad.calMs < 400) { vad.cal.push(peak); vad.calMs += ms; if (vad.calMs >= 400) { var sorted = vad.cal.slice().sort(function (a, b) { return a - b; }); companionNoiseFloor = sorted[Math.floor(sorted.length * 0.25)] || 0; vad.floor = companionNoiseFloor; } return; }
    if (!vad.speech) {
      vad.pre.push(block); vad.preN += block.length;
      while (vad.preN > 5600 && vad.pre.length) { vad.preN -= vad.pre[0].length; vad.pre.shift(); }
      if (peak >= (busy ? gates.busy : gates.idle)) vad.voiced += ms; else { vad.voiced = Math.max(0, vad.voiced - ms * 2); if (!busy && peak < gates.idle) { companionNoiseFloor = companionNoiseFloor ? companionNoiseFloor * 0.97 + peak * 0.03 : peak; vad.floor = companionNoiseFloor; } }
      if (vad.voiced >= (busy ? 180 : 120)) { vad.speech = true; vad.active = busy; vad.blocks = vad.pre.slice(); vad.samples = vad.preN; vad.silence = 0; vad.voiceMs = vad.voiced; companionHeardAt = Date.now(); if (busy) { companionReply = "Listening while acting…"; companionPaint(companionPrefs()); } }
      return;
    }
    vad.blocks.push(block); vad.samples += block.length; vad.fresh.push(block);
    if (peak >= (vad.active ? gates.busy : gates.idle)) { vad.silence = 0; vad.voiceMs += ms; } else vad.silence += ms;
    var now = Date.now(); if (!vad.consumed && !vad.partBusy && now - vad.partAt >= 450 && vad.samples >= 1600) { vad.partAt = now; companionPartial(vad); }
    if (vad.silence >= (vad.partText ? (/[.?!…]$/.test(vad.partText) ? 420 : 650) : 1000) || vad.samples >= (vad.active ? 16000 * 20 : 16000 * 30)) companionVadCommit();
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
      var live = [done, partial || stable].filter(Boolean).join(" ").trim();
      var folded = companionFold(live);
      if (!folded || folded === vad.partText) return;
      vad.partText = folded;
      companionLive = live.length > 80 ? live.slice(0, 79) + "…" : live; companionHeardAt = Date.now();
      companionReply = companionHearLine(companionLive); companionPaint(companionPrefs());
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
    if (!reflex) { companionReply = "Transcribing…"; companionSetPhase("transcribing"); }
    companionHandleUtterance(wavBytes(samples, 16000), reflex, voiceMs, Date.now());
  }
  companionVadReset();
