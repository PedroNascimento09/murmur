  var welcomeRetryAt = 0;
  var welcomePoll = 0;

  function welcomeSteps() {
    var steps = ["choose", "mic", "model"];
    if (welcome.choice !== "murmur") steps.push("practice");
    if (welcome.choice !== "dictate") steps.push("murmur");
    steps.push("done");
    return steps;
  }

  function welcomeStep() {
    var steps = welcomeSteps();
    return steps[Math.min(welcome.step, steps.length - 1)];
  }

  function welcomeSignature(step) {
    var models = hub.models || {};
    var parts = [models.dictation_ready, models.installing, models.install_error];
    hubModelRows("stt").forEach(function (row) { parts.push(row.id, row.installed, row.download, Math.round(Number(row.progress || 0) * 20)); });
    if (step === "murmur" || step === "done") {
      var writer = hub.writer || {};
      parts.push(writer.ready, writer.active, writer.provider, writer.error);
      hubModelRows("llm").forEach(function (row) { parts.push(row.id, row.installed, row.download, Math.round(Number(row.progress || 0) * 20)); });
    }
    return JSON.stringify(parts);
  }

  function welcomePending(step) {
    var models = hub.models || {};
    var sttBusy = Boolean(models.installing) || hubModelRows("stt").some(function (row) { return row.download; });
    var llmBusy = hubModelRows("llm").some(function (row) { return row.download; });
    if (step === "model" || step === "practice") return sttBusy || llmBusy;
    if (step === "murmur") return llmBusy;
    if (welcome.choice === "dictate") return sttBusy;
    var writer = hub.writer || {};
    if (welcome.murmur === "local" && (!writer.provider || writer.provider === "local")) {
      var id = welcome.localModel || "writer";
      var row = hubModelRows("llm").filter(function (item) { return item.id === id; })[0];
      if (row && (!row.installed || writer.active !== id)) return true;
    }
    return sttBusy || llmBusy;
  }

  async function welcomeSyncLocal() {
    var writer = hub.writer || {};
    if (writer.provider && writer.provider !== "local") return;
    var id = welcome.localModel || "writer";
    var row = hubModelRows("llm").filter(function (item) { return item.id === id; })[0];
    if (!row) return;
    if (row.installed) {
      if (writer.active !== id) {
        try {
          await api("/write/use", { method: "POST", body: JSON.stringify({ id: id }) });
          await hubLoadWriter(true);
        } catch (error) { void error; }
      }
      return;
    }
    var models = hub.models || {};
    var sttBusy = Boolean(models.installing) || hubModelRows("stt").some(function (item) { return item.download; });
    var llmBusy = hubModelRows("llm").some(function (item) { return item.download; });
    if (sttBusy || llmBusy || Date.now() < welcomeRetryAt) return;
    welcomeRetryAt = Date.now() + 15000;
    try {
      await api("/write/install", { method: "POST", body: JSON.stringify({ id: id }) });
      await hubLoadWriter(true);
    } catch (error) { void error; }
  }

  function welcomeRefresh(page, step) {
    if (step !== "model" && step !== "practice" && step !== "murmur" && step !== "done") return;
    var id = ++welcomePoll;
    var deadline = Date.now() + 600000;
    async function tick() {
      if (id !== welcomePoll || hub.route !== "welcome" || welcomeStep() !== step) return;
      var before = welcomeSignature(step);
      try {
        await hubLoadModels(true);
        if (step === "done") {
          await hubLoadWriter(true).catch(function () {});
          if (welcome.choice !== "dictate" && welcome.murmur === "local") await welcomeSyncLocal();
        }
        if (id !== welcomePoll || hub.route !== "welcome" || welcomeStep() !== step) return;
        if (welcomeSignature(step) !== before) {
          paintWelcome(page);
          return;
        }
      } catch (error) {
        void error;
      }
      if (welcomePending(step) && Date.now() < deadline) laterHub(tick, 2000);
    }
    laterHub(tick, step === "done" ? 1500 : 2000);
  }

  async function welcomeNext(page, step) {
    if (step === "model") {
      await saveSettings({ from: welcome.language, stt: welcome.model });
      var row = hubModelRows("stt").filter(function (item) { return item.id === welcome.model; })[0];
      if (row && !row.installed && !row.download) {
        try {
          await api("/models/download", { method: "POST", body: JSON.stringify({ id: welcome.model }) });
        } catch (error) {
          welcome.note = (error && error.message) || "The download did not start. Try again.";
          paintWelcome(page);
          return;
        }
        welcome.note = "";
        await hubLoadModels(true).catch(function () {});
      }
    }
    if (step === "murmur") {
      var ok = await welcomeSaveMurmur(page);
      if (!ok) return;
    }
    welcome.step += 1;
    paintWelcome(page);
  }

  async function welcomeSaveMurmur(page) {
    if (welcome.murmur === "local") {
      var id = welcome.localModel || "writer";
      await saveSettings({ writer: true, writer_provider: "local", writer_model: "", writer_base_url: "" });
      var row = hubModelRows("llm").filter(function (item) { return item.id === id; })[0];
      try {
        if (row && row.installed) await api("/write/use", { method: "POST", body: JSON.stringify({ id: id }) });
        else await api("/write/install", { method: "POST", body: JSON.stringify({ id: id }) });
      } catch (error) {
        if (((error && error.message) || "").indexOf("another download") === -1) {
          welcome.note = (error && error.message) || "AI Writer's model did not start downloading. Try again from the AI Writer page.";
          paintWelcome(page);
          return false;
        }
      }
      await hubLoadWriter(true).catch(function () {});
      return true;
    }
    var changes;
    if (welcome.murmur === "server") {
      var serverModel = (welcome.serverModel || "").trim();
      if (!serverModel) {
        welcome.note = "Pick a model from your local server, or start Ollama or LM Studio first.";
        paintWelcome(page);
        return false;
      }
      changes = { writer: true, writer_provider: welcome.serverProvider || "ollama", writer_model: serverModel, writer_base_url: welcome.serverBase || "" };
    } else if (welcome.murmur === "cli") {
      var command = (welcome.cliCommand || "").trim();
      if (!command) {
        welcome.note = "Type the command for the tool you use, for example claude.";
        paintWelcome(page);
        return false;
      }
      var cliModel = HUB_CLI_TOOLS.indexOf(command) !== -1 ? (welcome.cliModel || "").trim() : "";
      if (cliModel && (/\s/.test(cliModel) || cliModel.charAt(0) === "-")) {
        welcome.note = "The model name cannot have spaces or start with a dash.";
        paintWelcome(page);
        return false;
      }
      changes = { writer: true, writer_provider: "cli", writer_command: command, writer_model: cliModel };
    } else {
      var apiModel = (welcome.apiModel || "").trim();
      if (!apiModel) {
        welcome.note = "Pick a suggested model or type the model name.";
        paintWelcome(page);
        return false;
      }
      var key = (welcome.apiKey || "").trim();
      var keySaved = Boolean(hub.settings && hub.settings.writer_api_key_set && hub.settings.writer_provider === welcome.provider);
      if (!key && !keySaved && welcome.provider !== "custom") {
        welcome.note = "Paste your " + (hubProvider(welcome.provider) ? hubProvider(welcome.provider).label : welcome.provider) + " API key. It is stored only on this computer.";
        paintWelcome(page);
        return false;
      }
      var base = (welcome.apiBase || "").trim();
      if (welcome.provider === "custom" && !base) {
        welcome.note = "Type the server address, starting with https://.";
        paintWelcome(page);
        return false;
      }
      changes = { writer: true, writer_provider: welcome.provider, writer_model: apiModel, writer_base_url: welcome.provider === "custom" ? base : "" };
      if (key) changes.writer_api_key = key;
    }
    await saveSettings(changes);
    welcome.apiKey = "";
    try {
      await api("/write/prepare", { method: "POST" });
    } catch (error) {
      welcome.note = (error && error.message) || "Murmur could not start with these settings.";
      await hubLoadWriter(true).catch(function () {});
      paintWelcome(page);
      return false;
    }
    await hubLoadWriter(true).catch(function () {});
    return true;
  }
