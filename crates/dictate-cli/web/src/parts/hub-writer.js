  var writerReminders = [];
  var writerActivity = { entries: [], can_undo: false };
  var writerDiscoverBusy = false;
  var writerProviderQuery = "";
  var writerCliQuery = "";
  var writerCliFree = false;
  var writerBusyUntil = 0;
  var writerWatchUntil = 0;
  var writerPollIdle = 0;

  function writerProviders() { return hubAllProviders(); }
  function writerProvider(name) { return writerProviders().filter(function (row) { return row.name === name; })[0] || null; }
  function writerWatch(busyMs, watchMs) {
    writerBusyUntil = busyMs ? Date.now() + busyMs : 0;
    writerWatchUntil = watchMs ? Date.now() + watchMs : 0;
    writerPollIdle = 0;
  }

  async function writerLoadExtras() {
    try {
      var results = await Promise.all([api("/reminders"), api("/activity"), hubDiscover(), api("/eyes/vision").catch(function () { return null; })]);
      writerReminders = (results[0] && results[0].reminders) || [];
      writerActivity = results[1] || { entries: [], can_undo: false };
      hub.vision = results[3] || null;
    } catch (error) {
      writerReminders = [];
      writerActivity = { entries: [], can_undo: false };
    }
  }

  async function writerReloadLive() {
    var results = await Promise.all([hubLoadWriter(true), hubLoadModels(true).catch(function () { return null; }), api("/eyes/vision").catch(function () { return null; })]);
    if (results[2]) hub.vision = results[2];
  }

  async function bootWriter() {
    var page = document.getElementById("page");
    await Promise.all([hubLoadSettings(true), hubLoadModels(true), hubLoadWriter(true), api("/health/perf").then(function (perf) { hub.perf = perf || null; }).catch(function () {})]);
    await writerLoadExtras();
    paintWriter(page);
  }

  function writerStatus(settings, state) {
    var external = Boolean(state.provider && state.provider !== "local");
    var providerRow = writerProvider(settings.writer_provider || "local");
    var providerLabel = providerRow ? providerRow.label : "Local llama-server";
    var needsKey = Boolean(external && providerRow && providerRow.kind === "api" && !state.api_key_set);
    var model = state.model || "";
    var localRows = (state.models && state.models.length) ? state.models : hubModelRows("llm");
    var localInstalled = localRows.some(function (row) { return row.installed; });
    var needsModel = Boolean(!external && !state.ready && !state.loading && !state.error && !localInstalled);
    var on = Boolean(settings.writer);
    var text = needsKey ? "Add an API key"
      : state.ready && !on ? "AI Writer is off"
      : state.ready ? (external ? "Connected" : "AI Writer is running")
      : state.error || external ? "AI Writer needs one thing"
      : needsModel ? "Install a local AI model"
      : state.loading ? "AI Writer is starting"
      : "AI Writer is ready to start";
    var sub = needsKey ? providerLabel + " needs a key. Paste the key in the Writing AI card and press Save and use."
      : state.ready && !on ? "Press Start AI Writer to turn it on." + (external ? " Uses " + (state.provider_label || state.provider) + (model ? " (" + model + ")" : "") + "." : "")
      : state.ready ? (external ? "Uses " + (state.provider_label || state.provider) + (model ? " (" + model + ")" : "") + "." : "Model " + (model || hubActiveWriterName()) + " runs on this computer.")
      : state.error ? state.error
      : needsModel ? "Pick a model in the Writing AI card and press Install. It downloads once and stays on this computer."
      : state.loading ? "Model " + (model || hubActiveWriterName()) + " is starting."
      : external ? "Pick a provider, model and connection details in the Writing AI card below."
      : "Press Start AI Writer. The model loads on this computer.";
    return { text: text, sub: sub, bad: Boolean(state.error || needsKey), external: external, needsKey: needsKey, needsModel: needsModel, on: on };
  }

  function writerRealBusy() {
    var state = hub.writer || {};
    var localRows = (state.models && state.models.length) ? state.models : hubModelRows("llm");
    var vision = hub.vision || {};
    if (state.download || state.loading || state.installing || vision.loading) return true;
    if (localRows.some(function (row) { return row.download || row.installing; })) return true;
    return (vision.profiles || []).some(function (row) { return row.download || row.installing; });
  }

  function writerBusyNow() {
    if (Date.now() < writerBusyUntil) return true;
    if (writerRealBusy()) return true;
    return Date.now() < writerWatchUntil && writerPollIdle < 2;
  }

  function paintWriter(page) {
    var settings = hub.settings || {};
    var state = hub.writer || {};
    var localRows = (state.models && state.models.length) ? state.models : hubModelRows("llm");
    var localActive = (state.provider && state.provider !== "local") ? "" : state.active;
    var busy = writerActiveDownloads();
    var localBusy = busy.length > 0 || Boolean(state.loading);
    page.innerHTML =
      pageHead("AI Writer", "The AI that writes where your cursor is and acts in your apps. A separate helper looks at your screen only when needed.", null) +
      writerOverviewHtml(settings, state) +
      '<div id="writer-auto">' + writerAutoHtml(settings, state) + "</div>" +
      writerCardHtml("writer-card-ai", "01", "Writing AI", "The AI that writes your words and acts in apps. Pick one provider and one model.",
        '<input type="hidden" id="writer-provider" value="' + esc(settings.writer_provider || "local") + '" />' +
        writerEngineHtml(settings, state, localRows, localBusy)) +
      writerCardHtml("writer-card-vision", "02", "Screen vision", "A separate helper for screenshots and images. It only looks; it never writes or acts.",
        writerVisionHtml(hub.vision, settings, state)) +
      writerCardHtml("writer-card-behaviour", "03", "Murmur", "How Murmur handles your spoken requests and what it may do in your apps.", writerMurmurHtml(settings)) +
      writerCardHtml("writer-card-screen", "04", "Screen & pointer", "What Murmur may remember from the screen and how it shows its work.", writerScreenHtml(settings)) +
      writerCardHtml("writer-card-replies", "05", "Replies & notes", "Voice, sound, notes and small helpers around Murmur.", writerExtrasHtml(settings)) +
      writerCardHtml("writer-card-reminders", "06", "Reminders", "Things Murmur will remind you about.", writerRemindersHtml()) +
      writerCardHtml("writer-card-activity", "07", "Recent actions", "What Murmur did on this computer. Anything you did not name asks first.", writerActivityHtml());

    bindWriter(page);
    if (writerBusyNow()) {
      laterHub(async function () {
        if (hub.route !== "writer") return;
        try {
          await writerReloadLive();
          if (writerRealBusy()) writerPollIdle = 0; else writerPollIdle += 1;
          if (!writerRealBusy() && writerPollIdle >= 2) {
            writerPollIdle = 0;
            writerWatchUntil = 0;
            await writerLoadExtras();
          }
        } catch (error) { void error; }
        if (hub.route === "writer") paintWriter(page);
      }, 1200);
    }
  }

  function bindWriter(page) {
    writerBindJumps(page);
    bindSwitches(page, async function (key) {
      if (key === "writer" && hub.settings && hub.settings.writer) {
        try {
          await api("/write/prepare", { method: "POST" });
          await writerReloadLive();
        } catch (error) { reportError(error); }
      }
      if (hub.route === "writer") paintWriter(page);
    });
    var saveEngine = page.querySelector("#writer-provider-save");
    if (saveEngine) saveEngine.addEventListener("click", async function () {
      function value(id) { var node = page.querySelector(id); return node ? node.value.trim() : ""; }
      var provider = value("#writer-provider") || "local";
      var changes = { writer: true, writer_provider: provider, writer_base_url: value("#writer-base-url"), writer_model: value("#writer-model"), writer_command: value("#writer-command"), writer_context_window: Math.max(0, Number(value("#writer-context")) || 0) };
      if (provider === "cli" && changes.writer_model && (/\s/.test(changes.writer_model) || changes.writer_model.charAt(0) === "-")) {
        reportError(new Error("The model name cannot have spaces or start with a dash."));
        return;
      }
      var key = value("#writer-api-key");
      if (key) changes.writer_api_key = key;
      try {
        await saveSettings(changes);
        var prepared = true;
        try { await api("/write/prepare", { method: "POST" }); } catch (error) { prepared = false; reportError(error); }
        if (prepared) writerWatch(15000, 120000);
        await writerReloadLive();
        paintWriter(page);
        var savedState = page.querySelector("#writer-provider-state");
        if (savedState) savedState.textContent = prepared ? "Saved and ready." : "Saved.";
      } catch (error) { reportError(error); }
    });
    bindAiPick(page, "writer-provider-search", "data-writer-provider-pick", function () {
      var current = page.querySelector("#writer-provider");
      var command = page.querySelector("#writer-command");
      return writerPickKey(current ? current.value : "local", command ? command.value : "");
    }, function (key) {
      writerPaintProvider(page, key);
      var picked = key.indexOf("cli:") === 0 ? null : writerProvider(key);
      if (picked && picked.kind === "server") writerRefreshServer(page, picked);
    }, function (value) { writerProviderQuery = value; });
    var setup = page.querySelector("#writer-provider-setup");
    if (setup) {
      setup.addEventListener("click", function (event) {
        var target = event.target && event.target.closest ? event.target.closest("[data-cli-model], #writer-cli-free, [data-writer-server-model]") : null;
        if (!target || !setup.contains(target)) return;
        var model = page.querySelector("#writer-model");
        if (target.hasAttribute("data-writer-server-model")) {
          var provider = target.dataset.writerServerProvider;
          var base = target.dataset.writerServerBase || "";
          var known = writerProvider(provider);
          saveSettings({ writer: true, writer_provider: provider, writer_base_url: known && known.base === base ? "" : base, writer_model: target.dataset.writerServerModel })
            .then(function () { return writerReloadLive(); })
            .then(function () { if (hub.route === "writer") paintWriter(page); })
            .catch(reportError);
          return;
        }
        if (target.id === "writer-cli-free") {
          writerCliFree = !writerCliFree;
          target.classList.toggle("is-on", writerCliFree);
          target.setAttribute("aria-pressed", writerCliFree ? "true" : "false");
          var tool = (page.querySelector("#writer-command") || {}).value || "";
          var list = page.querySelector("#writer-cli-list");
          if (list) list.innerHTML = hubCliModelRowsHtml(tool, model ? model.value : "", writerCliQuery, writerCliFree);
          return;
        }
        if (model) model.value = target.dataset.cliModel || "";
        page.querySelectorAll("#writer-cli-list [data-cli-model]").forEach(function (row) {
          var on = (row.dataset.cliModel || "") === (model ? model.value : "");
          row.classList.toggle("is-on", on); row.setAttribute("aria-pressed", on ? "true" : "false");
        });
      });
      setup.addEventListener("input", function (event) {
        var target = event.target;
        if (!target || !target.id) return;
        var model = page.querySelector("#writer-model");
        var tool = (page.querySelector("#writer-command") || {}).value || "";
        if (target.id === "writer-cli-search") {
          writerCliQuery = target.value;
          var list = page.querySelector("#writer-cli-list"); if (list) list.innerHTML = hubCliModelRowsHtml(tool, model ? model.value : "", writerCliQuery, writerCliFree);
        } else if (target.id === "writer-cli-manual") {
          if (model) model.value = target.value.trim();
          page.querySelectorAll("#writer-cli-list [data-cli-model]").forEach(function (row) {
            var on = (row.dataset.cliModel || "") === (model ? model.value : "");
            row.classList.toggle("is-on", on); row.setAttribute("aria-pressed", on ? "true" : "false");
          });
        }
      });
    }
    if (hub.settings && hub.settings.writer_provider === "cli") {
      var initialTool = String(hub.settings.writer_command || "").trim();
      if (HUB_CLI_TOOLS.indexOf(initialTool) !== -1) writerCliLoadModels(page, initialTool);
    }
    bindChoice(page, "[data-writer-model-pick]", function (button) {
      var model = page.querySelector("#writer-model");
      if (model) model.value = button.dataset.writerModelPick;
      page.querySelectorAll("[data-writer-model-pick]").forEach(function (other) { other.setAttribute("aria-pressed", other === button ? "true" : "false"); });
    });
    var modelInput = page.querySelector("#writer-model");
    if (modelInput) modelInput.addEventListener("input", function () {
      page.querySelectorAll("[data-writer-model-pick]").forEach(function (button) { button.setAttribute("aria-pressed", button.dataset.writerModelPick === modelInput.value.trim() ? "true" : "false"); });
    });
    var localSearch = page.querySelector("#writer-local-search");
    if (localSearch) localSearch.addEventListener("input", function () {
      var query = localSearch.value.trim().toLowerCase();
      var shown = 0;
      page.querySelectorAll("#writer-local-rows .model-row").forEach(function (row) {
        var hit = !query || (row.dataset.modelSearch || "").indexOf(query) !== -1;
        row.hidden = !hit; if (hit) shown += 1;
      });
      var empty = page.querySelector("#writer-local-empty");
      if (empty) empty.hidden = shown > 0;
    });
    var discoverRefresh = page.querySelector("#writer-discover-refresh");
    if (discoverRefresh) discoverRefresh.addEventListener("click", async function () {
      writerDiscoverBusy = true;
      hubCliForget();
      paintWriter(page);
      await hubDiscover();
      writerDiscoverBusy = false;
      if (hub.route === "writer") paintWriter(page);
    });
    var device = page.querySelector("#writer-device");
    if (device) device.addEventListener("change", async function () {
      try { await saveSettings({ writer_device: device.value }); } catch (error) { reportError(error); }
    });
    var clearScreen = page.querySelector("#writer-screen-clear");
    if (clearScreen) clearScreen.addEventListener("click", async function () {
      try {
        await api("/eyes/clear", { method: "POST" });
        clearScreen.textContent = "Screen memory cleared";
      } catch (error) { reportError(error); }
    });
    var pointers = page.querySelector("#writer-pointers");
    if (pointers) pointers.addEventListener("change", async function () {
      try { await saveSettings({ annotation_seconds: Number(pointers.value) }); } catch (error) { reportError(error); }
    });
    var cursorSpeed = page.querySelector("#writer-cursor-speed");
    if (cursorSpeed) cursorSpeed.addEventListener("change", async function () {
      try { await saveSettings({ cursor_speed: cursorSpeed.value }); } catch (error) { reportError(error); }
    });
    var pointerTolerance = page.querySelector("#writer-pointer-tolerance");
    if (pointerTolerance) pointerTolerance.addEventListener("change", async function () {
      try { await saveSettings({ pointer_tolerance: pointerTolerance.value }); } catch (error) { reportError(error); }
    });
    writerBindMode(page);
    var visionMode = page.querySelector("#writer-vision-mode");
    if (visionMode) visionMode.addEventListener("change", async function () {
      try {
        await saveSettings({ writer_vision: visionMode.value });
        await writerReloadLive();
        if (hub.route === "writer") paintWriter(page);
      } catch (error) { reportError(error); }
    });
    var visionAuto = page.querySelector("#writer-vision-auto");
    if (visionAuto) visionAuto.addEventListener("click", async function () {
      try {
        await saveSettings({ vision_model: "" });
        await writerReloadLive();
        if (hub.route === "writer") paintWriter(page);
      } catch (error) { reportError(error); }
    });
    var instructions = page.querySelector("#writer-instructions");
    if (instructions) instructions.addEventListener("change", async function () {
      try { await saveSettings({ writer_instructions: instructions.value }); } catch (error) { reportError(error); }
    });
    var excludedSave = page.querySelector("#writer-excluded-save"); if (excludedSave) excludedSave.addEventListener("click", function () { var field = page.querySelector("#writer-excluded-apps"); saveSettings({ excluded_apps: (field ? field.value : "").split(",").map(function (name) { return name.trim(); }).filter(Boolean) }).catch(reportError); });
    var appNoteSave = page.querySelector("#writer-app-note-save");
    if (appNoteSave) appNoteSave.addEventListener("click", async function () {
      var processField = page.querySelector("#writer-app-note-process");
      var noteField = page.querySelector("#writer-app-note");
      var processName = (processField ? processField.value : "").trim().toLowerCase();
      var note = noteField ? noteField.value : "";
      if (!processName) { reportError(new Error("Type the app name first, such as notepad.exe.")); return; }
      try {
        var map = Object.assign({}, (hub.settings && hub.settings.app_instructions) || {});
        if (note.trim()) map[processName] = note; else delete map[processName];
        await saveSettings({ app_instructions: map });
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-writer-use]", async function (button) {
      writerWatch(20000, 300000);
      try {
        await saveSettings({ writer: true, writer_provider: "local", writer_model: "", writer_base_url: "" });
        await api("/write/use", { method: "POST", body: JSON.stringify({ id: button.dataset.writerUse }) });
        await writerReloadLive();
        paintWriter(page);
      } catch (error) { writerWatch(0, 0); throw error; }
    });
    bindChoice(page, "[data-writer-install]", async function (button) {
      writerWatch(20000, 300000);
      try {
        await api("/write/install", { method: "POST", body: JSON.stringify({ id: button.dataset.writerInstall }) });
        await Promise.all([writerReloadLive(), writerLoadExtras()]);
        paintWriter(page);
      } catch (error) { writerWatch(0, 0); throw error; }
    });
    bindChoice(page, "[data-vision-install]", async function (button) {
      writerWatch(20000, 300000);
      try {
        await api("/eyes/vision/install", { method: "POST", body: JSON.stringify({ id: button.dataset.visionInstall }) });
        await writerReloadLive();
        paintWriter(page);
      } catch (error) { writerWatch(0, 0); throw error; }
    });
    bindChoice(page, "[data-vision-use]", async function (button) {
      await saveSettings({ vision_model: button.dataset.visionUse });
      await writerReloadLive();
      paintWriter(page);
    });
    bindChoice(page, "[data-writer-cancel]", async function () {
      writerWatch(0, 0);
      try {
        await api("/write/cancel", { method: "POST" });
        await Promise.all([writerReloadLive(), writerLoadExtras()]);
        paintWriter(page);
      } catch (error) { throw error; }
    });
    function writerFocus(selectors) {
      for (var index = 0; index < selectors.length; index += 1) {
        var node = page.querySelector(selectors[index]);
        if (node) { node.scrollIntoView({ block: "center" }); if (node.focus) node.focus(); return; }
      }
    }
    var focusKey = page.querySelector("#writer-focus-key");
    if (focusKey) focusKey.addEventListener("click", function () { writerFocus(["#writer-api-key", "#writer-provider-setup"]); });
    var focusModel = page.querySelector("#writer-focus-model");
    if (focusModel) focusModel.addEventListener("click", function () { writerFocus(["#writer-local-search", "#writer-provider-setup"]); });
    var autoSetup = page.querySelector("#writer-auto-setup");
    if (autoSetup) autoSetup.addEventListener("click", async function () {
      writerWatch(20000, 600000);
      try {
        await saveSettings({ writer: true, writer_provider: "local", writer_model: "", writer_base_url: "", writer_actions: true });
        await api("/write/setup", { method: "POST" });
        await writerReloadLive();
        paintWriter(page);
      } catch (error) { writerWatch(0, 0); reportError(error); }
    });
    var prepare = page.querySelector("#writer-prepare");
    if (prepare) prepare.addEventListener("click", async function () {
      try {
        prepare.disabled = true;
        prepare.textContent = "Preparing…";
        writerWatch(15000, 120000);
        if (hub.settings && !hub.settings.writer) await saveSettings({ writer: true });
        await api("/write/prepare", { method: "POST" });
        await writerReloadLive();
        paintWriter(page);
      } catch (error) {
        writerWatch(0, 0);
        prepare.disabled = false;
        prepare.innerHTML = icon("refresh", 12) + " Start AI Writer";
        reportError(error);
      }
    });
    bindChoice(page, "[data-reminder-cancel]", async function (button) {
      await api("/reminders/cancel", { method: "POST", body: JSON.stringify({ id: button.dataset.reminderCancel }) });
      await writerLoadExtras();
      paintWriter(page);
    });
    var undoFile = page.querySelector("#writer-undo-file");
    if (undoFile) undoFile.addEventListener("click", async function () {
      try {
        await api("/activity/undo", { method: "POST" });
        await writerLoadExtras();
        paintWriter(page);
      } catch (error) { reportError(error); }
    });
    var refresh = page.querySelector("#writer-activity-refresh");
    if (refresh) refresh.addEventListener("click", async function () {
      await writerLoadExtras();
      paintWriter(page);
    });
  }
