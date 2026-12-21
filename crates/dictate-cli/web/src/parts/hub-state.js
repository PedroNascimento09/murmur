  var LANGUAGES = [["en", "English"], ["es", "Spanish"], ["fr", "French"], ["de", "German"], ["it", "Italian"], ["pt", "Portuguese"], ["nl", "Dutch"], ["pl", "Polish"], ["ru", "Russian"], ["tr", "Turkish"], ["uk", "Ukrainian"], ["sv", "Swedish"], ["da", "Danish"], ["no", "Norwegian"], ["fi", "Finnish"], ["cs", "Czech"], ["sk", "Slovak"], ["el", "Greek"], ["hu", "Hungarian"], ["ro", "Romanian"], ["ca", "Catalan"], ["ar", "Arabic"], ["hi", "Hindi"], ["ja", "Japanese"], ["ko", "Korean"], ["zh", "Chinese"]];
  var HUB_TONES = [
    ["formal", "Formal", "Capitals and a full stop.", "Could we meet tomorrow at ten?"],
    ["casual", "Casual", "Lowercase start, no final stop.", "could we meet tomorrow at ten"],
    ["excited", "Excited", "Ends on an exclamation mark.", "Could we meet tomorrow at ten!"]
  ];

  var hub = {
    route: "home",
    settings: null,
    models: null,
    writer: null,
    intel: null,
    history: null,
    notes: null,
    vocab: null,
    health: null,
    update: null,
    discover: null,
    vision: null,
    mics: null,
    timers: []
  };

  function hubLanguageName(code) {
    var found = LANGUAGES.filter(function (pair) { return pair[0] === code; })[0];
    return found ? found[1] : String(code || "").toUpperCase();
  }

  function hubToneInfo(style) {
    var found = HUB_TONES.filter(function (row) { return row[0] === style; })[0];
    return found
      ? { id: found[0], label: found[1], desc: found[2], example: found[3] }
      : { id: "", label: "As spoken", desc: "Words arrive the way you said them.", example: "No tone is applied." };
  }

  function hubVersionLabel() {
    var raw = document.querySelector('meta[name="dictate-version"]');
    var value = raw ? String(raw.content || "").trim() : "";
    return value ? "v" + value : "";
  }

  function hubInvoke(cmd, args) {
    var core = window.__TAURI__ && window.__TAURI__.core;
    var invoke = core && core.invoke ? core.invoke : window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke;
    if (!invoke) return Promise.reject(new Error("This only works inside the Murmur app."));
    return invoke(cmd, args || {});
  }

  function clearHubTimers() {
    hub.timers.forEach(function (id) { clearTimeout(id); clearInterval(id); });
    hub.timers = [];
  }

  function laterHub(fn, ms) {
    var id = setTimeout(fn, ms);
    hub.timers.push(id);
    return id;
  }

  async function hubLoadSettings(fresh) {
    hub.settings = await api("/settings", { fresh: fresh !== false });
    return hub.settings;
  }

  async function hubLoadModels(fresh) {
    hub.models = await api("/models", { fresh: fresh !== false });
    return hub.models;
  }

  async function hubLoadWriter(fresh) {
    hub.writer = await api("/write/state", { fresh: fresh !== false });
    return hub.writer;
  }

  async function hubLoadIntel(fresh) {
    hub.intel = await api("/intelligence", { fresh: fresh !== false });
    return hub.intel;
  }

  function hubModelRows(kind) {
    return ((hub.models && hub.models.models) || []).filter(function (row) { return row.kind === kind; });
  }

  function hubActiveSttName() {
    var id = hub.settings && hub.settings.stt;
    var found = hubModelRows("stt").filter(function (row) { return row.id === id; })[0];
    return found ? found.name : (id || "No model");
  }

  function hubActiveWriterName() {
    var writer = hub.writer || (hub.models && hub.models.writer) || {};
    return writer.model || writer.active || "No writer model";
  }
