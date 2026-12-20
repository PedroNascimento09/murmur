  var surfaceRoot = el("page");
  var surfaceMic = null;
  var surfaceLevel = 0;
  var surfaceBusy = false;
  function wavBytes(samples, rate) {
    var buffer = new ArrayBuffer(44 + samples.length * 2);
    var view = new DataView(buffer);
    function tag(offset, text) {
      for (var index = 0; index < text.length; index += 1) view.setUint8(offset + index, text.charCodeAt(index));
    }
    tag(0, "RIFF"); view.setUint32(4, 36 + samples.length * 2, true); tag(8, "WAVE"); tag(12, "fmt ");
    view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
    view.setUint32(24, rate, true); view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
    tag(36, "data"); view.setUint32(40, samples.length * 2, true);
    var at = 44;
    for (var index = 0; index < samples.length; index += 1) {
      var sample = Math.max(-1, Math.min(1, samples[index]));
      view.setInt16(at, sample < 0 ? sample * 0x8000 : sample * 0x7fff, true);
      at += 2;
    }
    return new Blob([view], { type: "audio/wav" });
  }
  function surfaceHide() {
    var path = location.pathname.replace(/^\/+|\/+$/g, "");
    if (path === "island") {
      var core = window.__TAURI__ && window.__TAURI__.core;
      var invoke = core && core.invoke ? core.invoke : window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke;
      if (invoke) { invoke("hide_island").catch(function () {}); return; }
    }
    var tauri = window.__TAURI__ && window.__TAURI__.window;
    if (tauri && tauri.getCurrentWindow) tauri.getCurrentWindow().hide();
  }
  var surfaceSettings = null;
  var surfaceSettingsBusy = false;
  var surfaceSettingsWaiters = [];
  async function surfacePrefs() {
    if (surfaceSettings) return surfaceSettings;
    if (surfaceSettingsBusy) return new Promise(function (resolve) { surfaceSettingsWaiters.push(resolve); });
    surfaceSettingsBusy = true;
    surfaceSettings = await api("/settings").catch(function () { return {}; });
    surfaceSettingsWaiters.forEach(function (resolve) { resolve(surfaceSettings); });
    surfaceSettingsWaiters = [];
    return surfaceSettings;
  }
  async function surfaceListen(seconds, handle, keep, onSamples, isolate) {
    var prefs = await surfacePrefs();
    var strong = isolate || (prefs && prefs.echo_cancel);
    var audio = strong ? { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } : {};
    if (prefs && prefs.microphone) audio.deviceId = { ideal: String(prefs.microphone).trim() };
    var stream = await navigator.mediaDevices.getUserMedia({ audio: Object.keys(audio).length ? audio : true });
    var context = new (window.AudioContext || window.webkitAudioContext)({ sampleRate: 16000 });
    var source = context.createMediaStreamSource(stream);
    var moduleUrl = URL.createObjectURL(
      new Blob(
        [
          'class DictateTap extends AudioWorkletProcessor { process(inputs) { var channel = inputs[0] && inputs[0][0]; if (channel) this.port.postMessage(channel.slice(0)); return true; } } registerProcessor("dictate-tap", DictateTap);'
        ],
        { type: "application/javascript" }
      )
    );
    await context.audioWorklet.addModule(moduleUrl);
    var tap = new AudioWorkletNode(context, "dictate-tap");
    var chunks = [], total = 0, windowChunks = [], windowTotal = 0;
    var limit = seconds ? Math.round(seconds * 16000) : 0;
    var closed = false;
    function build(list, length) {
      var samples = new Float32Array(length), at = 0;
      list.forEach(function (chunk) { samples.set(chunk, at); at += chunk.length; });
      return samples;
    }
    function flush() {
      var samples = build(windowChunks, windowTotal);
      windowChunks = [];
      windowTotal = 0;
      if (!keep) { chunks = []; total = 0; }
      if (samples.length) handle({ wav: wavBytes(samples, 16000), startedAt: Date.now() - Math.round((samples.length * 1000) / 16000) });
    }
    tap.port.onmessage = function (event) {
      if (closed) return;
      var block = event.data;
      chunks.push(block);
      total += block.length;
      windowChunks.push(block);
      windowTotal += block.length;
      if (onSamples) onSamples(block);
      var peak = 0;
      for (var index = 0; index < block.length; index += 32) {
        var value = Math.abs(block[index]);
        if (value > peak) peak = value;
      }
      surfaceLevel = peak;
      handle({ level: peak });
      if (limit && windowTotal >= limit) flush();
    };
    source.connect(tap);
    tap.connect(context.destination);
    return {
      take: function (from) {
        var skip = from ? Math.min(total, from) : 0, list = [], length = 0;
        for (var index = 0; index < chunks.length; index += 1) {
          var chunk = chunks[index];
          if (skip >= chunk.length) { skip -= chunk.length; continue; }
          var piece = chunk.slice(skip); list.push(piece); length += piece.length; skip = 0;
        }
        return wavBytes(build(list, length), 16000);
      },
      count: function () { return total; },
      drain: function () { if (!total) return null; var samples = build(chunks, total); chunks = []; total = 0; return wavBytes(samples, 16000); },
      stop: function (keep) {
        if (closed) return;
        if (keep) flush();
        closed = true;
        tap.disconnect();
        source.disconnect();
        URL.revokeObjectURL(moduleUrl);
        stream.getTracks().forEach(function (track) { track.stop(); });
        context.close();
      }
    };
  }
  function surfaceHitPost(rects) {
    var core = window.__TAURI__ && window.__TAURI__.core;
    var invoke = core && core.invoke ? core.invoke : window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke;
    if (!invoke) return;
    var clean = [];
    for (var index = 0; index < rects.length && clean.length < 8; index += 1) {
      var rect = rects[index];
      if (!rect || !isFinite(rect.left) || !isFinite(rect.top) || rect.width <= 0 || rect.height <= 0) continue;
      clean.push([rect.left, rect.top, rect.width, rect.height, rect.radius || 0]);
    }
    invoke("surface_hit", { rects: clean }).catch(function () {});
  }
  function surfaceHit(nodes) {
    window.requestAnimationFrame(function () {
      var rects = [];
      for (var index = 0; index < nodes.length; index += 1) {
        var node = nodes[index];
        if (!node || node.hidden) continue;
        var style = window.getComputedStyle(node);
        if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) === 0) continue;
        var box = node.getBoundingClientRect();
        if (box.width > 0 && box.height > 0) {
          var radius = parseFloat(style.borderTopLeftRadius) || 0;
          if (style.borderTopLeftRadius.indexOf("%") !== -1) radius = Math.min(box.width, box.height) * radius / 100;
          rects.push({ left: box.left, top: box.top, width: box.width, height: box.height, radius: radius });
        }
      }
      surfaceHitPost(rects);
    });
  }
  document.addEventListener("click", function (event) {
    var node = event.target.closest("[data-act]");
    if (!node) return;
    if (node.dataset.act === "surface-hide") surfaceHide();
  });

