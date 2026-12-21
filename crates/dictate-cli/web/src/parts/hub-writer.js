  var writerReminders = [];
  var writerActivity = { entries: [], can_undo: false };
  var writerDiscoverBusy = false;
  var writerProviderQuery = "";
  var writerCliQuery = "";
  var writerCliFree = false;

  function writerProviders() {
    return hubAllProviders();
  }

  function writerProvider(name) {
    return writerProviders().filter(function (row) { return row.name === name; })[0] || null;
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

  async function bootWriter() {
    var page = document.getElementById("page");
    await Promise.all([hubLoadSettings(true), hubLoadModels(true), hubLoadWriter(true)]);
    await writerLoadExtras();
    paintWriter(page);
  }

  function writerStatus(settings, state) {
    var external = Boolean(state.provider && state.provider !== "local");
    var providerRow = writerProvider(settings.writer_provider || "local");
    var providerLabel = providerRow ? providerRow.label : "Local llama-server";
    var needsKey = Boolean(external && providerRow && providerRow.kind === "api" && !state.api_key_set);
    var model = state.model || "";
    var text = needsKey ? "Add an API key" : state.ready ? (external ? "Connected" : "AI Writer is ready") : state.error ? "AI Writer did not start" : external ? "AI Writer needs one thing" : state.loading ? "AI Writer is starting" : "AI Writer is off";
    var sub = needsKey ? providerLabel + " needs a key. Open the AI setup below, paste the key and press Save and use."
      : state.ready ? (external ? "Uses " + (state.provider_label || state.provider) + (model ? " (" + model + ")" : "") + "." : "Model " + (model || hubActiveWriterName()) + " runs on this computer.")
      : state.error ? state.error : external ? "Pick a provider, model and connection details."
      : state.loading ? "Model " + (model || hubActiveWriterName()) + " is starting."
      : "Press Start AI Writer. The model loads on this computer.";
    return { text: text, sub: sub, bad: Boolean(state.error || needsKey), external: external };
  }

  function paintWriter(page) {
    var settings = hub.settings || {};
    var state = hub.writer || {};
    var devices = state.devices || [];
    var downloading = Boolean(state.download);
    var visionBusy = ((hub.vision && hub.vision.profiles) || []).some(function (row) { return row.download; });
    var percent = Math.round(Number(state.progress || 0) * 100);
    var status = writerStatus(settings, state);
    var deviceOptions = '<option value="">Auto</option>' + devices.map(function (name) {
      return '<option value="' + esc(name) + '"' + (name === settings.writer_device ? " selected" : "") + ">" + esc(name) + "</option>";
    }).join("");
    var stay = Number(settings.annotation_seconds || 8);
    var annotationOptions = [4, 8, 15, 30].map(function (seconds) {
      return '<option value="' + seconds + '"' + (seconds === stay ? " selected" : "") + ">" + seconds + " seconds</option>";
    }).join("");
    var cursorSpeed = settings.cursor_speed === "fast" ? "fast" : "normal";
    var speedOptions = [["normal", "Normal"], ["fast", "Fast"]].map(function (item) {
      return '<option value="' + item[0] + '"' + (item[0] === cursorSpeed ? " selected" : "") + ">" + item[1] + "</option>";
    }).join("");
    var localRows = (state.models && state.models.length) ? state.models : hubModelRows("llm");
    var localActive = status.external ? "" : state.active;
    var localBusy = localRows.some(function (row) { return row.download; });
    var switchesHtml =
      switchRow("Turn AI Writer & Murmur on", "writer", Boolean(settings.writer), "Use the Murmur shortcut for AI Writer writing and Murmur tasks.") +
      switchRow("Show me the draft before it lands", "writer_review", Boolean(settings.writer_review), "You read the draft in the card and press Confirm to insert it.") +
      switchRow("Let Murmur click and type in your apps", "writer_actions", Boolean(settings.writer_actions), "It reads the window, clicks, types, opens files and runs commands. It asks before anything you did not name.") +
      switchRow("Remember notes", "manage_memory", Boolean(settings.manage_memory), "Keep notes between requests.") +
      switchRow("Show tips", "show_tips", settings.show_tips !== false, "A short help note on screen when a window shows an error or opens again. It never shows while you type.") +
      switchRow("Keep a short screen memory", "screen_memory", Boolean(settings.screen_memory), "Keeps the last four frames of the front window in memory only, so Murmur can answer questions about what just happened. Off captures the screen only when you ask a screen question.") +
      switchRow("Voice replies (TTS)", "voice_replies", Boolean(settings.voice_replies), "Speaks short Murmur replies aloud on this PC. It stops at once when you start talking.") +
      switchRow("Silent background actions", "silent_actions", Boolean(settings.silent_actions), "Presses controls and fills empty fields through Windows UI Automation without moving the pointer or taking focus. Falls back to the visible glide when a control does not support it.") +
      '<div class="row"><div class="row-text"><strong>Graphics card</strong><span>Which card runs Murmur.</span></div><select class="input select" id="writer-device" aria-label="Graphics card">' + deviceOptions + "</select></div>" +
      '<div class="row"><div class="row-text"><strong>Pointer highlight</strong><span>How long an on-screen highlight stays.</span></div><select class="input select" id="writer-pointers" aria-label="Pointer highlight">' + annotationOptions + "</select></div>" +
      '<div class="row"><div class="row-text"><strong>Cursor speed</strong><span>Normal glides to each click. Fast moves without the visible glide.</span></div><select class="input select" id="writer-cursor-speed" aria-label="Cursor speed">' + speedOptions + "</select></div>";
    var tryHtml =
      '<div class="try-split"><div class="try-pane"><span class="try-pane-label">Input</span><textarea id="writer-try-input" placeholder="Ask AI Writer something…" aria-label="Ask AI Writer"></textarea></div>' +
      '<div class="try-pane"><span class="try-pane-label">Output</span><pre class="try-out" id="writer-try-out"></pre></div></div>' +
      '<div class="actions-row try-actions"><button type="button" class="btn btn-sm btn-primary" id="writer-try-go">Write</button>' +
      '<button type="button" class="btn btn-sm" id="writer-try-insert">Insert at cursor</button>' +
      '<button type="button" class="btn btn-sm btn-ghost" id="writer-try-copy">Copy</button>' +
      '<span class="row-val" id="writer-try-state"></span></div>';
    page.innerHTML =
      pageHead("AI Writer", "One AI writes where your cursor is and does tasks in your apps. Pick it below.", null) +
      '<div class="strip-banner" aria-label="AI Writer status"><span class="dot ' + (state.ready && !status.bad ? "is-ok" : status.bad ? "is-bad" : "is-off") + '" aria-hidden="true"></span>' +
      "<div><strong>" + esc(status.text) + "</strong> <span>" + esc(status.sub) + "</span></div>" +
      '<span class="actions-row">' + (downloading ? '<span class="progress progress-wide" aria-label="Downloading"><span class="progress-bar" style="width:' + (percent || 8) + '%"></span></span>' : "") +
      '<button type="button" class="btn btn-sm' + (state.ready ? "" : " btn-primary") + '" id="writer-prepare">' + icon("refresh", 12) + (state.ready ? " Check again" : " Start AI Writer") + "</button></span></div>" +
      section("AI", "Only the chosen one writes and acts for you. Everything else stays installed for later.",
        '<input type="hidden" id="writer-provider" value="' + esc(settings.writer_provider || "local") + '" />' +
        writerEngineHtml(settings, state, localRows, localBusy)) +
      section("Screen vision", "What Murmur can see when you ask about an image, a page or a video.", writerVisionHtml(hub.vision)) +
      section("Try it", "Type a request and see what AI Writer writes back. Voice requests land at your cursor.", tryHtml) +
      section("Behaviour", "What AI Writer and Murmur may do when you speak.",
        '<details class="adv"><summary>Switches and options<span class="adv-state">' + (settings.writer ? "AI Writer on" : "AI Writer off") + '</span></summary><div class="adv-body">' + switchesHtml + "</div></details>") +
      section("Activity", "Reminders and what Murmur did on this computer.",
        '<details class="adv"><summary>Reminders and computer activity<span class="adv-state">' + (writerReminders.length ? writerReminders.length + " reminder" + (writerReminders.length === 1 ? "" : "s") : "No reminders") + '</span></summary><div class="adv-body">' +
        '<p class="ai-pick-head">' + icon("clock", 12) + "<span>Reminders</span></p>" + writerRemindersHtml() +
        '<p class="ai-pick-head">' + icon("keyboard", 12) + "<span>Computer activity</span></p>" + writerActivityHtml() + "</div></details>");

    bindWriter(page);
    if (downloading || localBusy || visionBusy || (!state.ready && !state.error && state.loading)) {
      laterHub(async function () {
        if (hub.route !== "writer") return;
        try {
          await Promise.all([hubLoadWriter(true), hubLoadModels(true).catch(function () { return null; }), writerLoadExtras()]);
          if (hub.route === "writer") paintWriter(page);
        } catch (error) { void error; }
      }, 1500);
    }
  }

  function writerPaintProvider(page, key) {
    var isCli = key.indexOf("cli:") === 0;
    var provider = isCli ? "cli" : key;
    var picked = writerProvider(provider) || { name: provider, label: provider, base: "", models: [], kind: "api" };
    var hidden = page.querySelector("#writer-provider");
    if (hidden) hidden.value = provider;
    var commandInput = page.querySelector("#writer-command");
    var existing = String((hub.settings && hub.settings.writer_command) || "").trim();
    var tool = isCli && key !== "cli:other" ? key.slice(4) : "";
    if (commandInput && isCli) commandInput.value = tool || (HUB_CLI_TOOLS.indexOf(existing) === -1 ? existing : "");
    var savedTool = hub.settings && hub.settings.writer_provider === "cli" && HUB_CLI_TOOLS.indexOf(existing) !== -1 ? existing : "";
    page.querySelectorAll("[data-writer-provider-pick]").forEach(function (row) {
      var on = row.dataset.writerProviderPick === key;
      row.classList.toggle("is-on", on);
      row.setAttribute("aria-pressed", on ? "true" : "false");
    });
    page.querySelectorAll("[data-writer-kind]").forEach(function (row) {
      row.hidden = row.dataset.writerKind.split(" ").indexOf(picked.kind) === -1;
    });
    var commandRow = page.querySelector("[data-writer-command-row]");
    if (commandRow) commandRow.hidden = !isCli || Boolean(tool);
    var wrap = page.querySelector("#writer-cli-wrap");
    if (wrap) wrap.hidden = !tool;
    var model = page.querySelector("#writer-model");
    if (tool) {
      if (model) model.value = tool === savedTool ? String((hub.settings && hub.settings.writer_model) || "") : "";
      writerCliQuery = "";
      writerCliFree = false;
      writerCliLoadModels(page, tool);
    } else if (wrap) {
      wrap.innerHTML = "";
    }
    var hints = page.querySelector("#writer-model-hints");
    if (hints) hints.innerHTML = (picked.models || []).map(function (item) { return '<option value="' + esc(item) + '"></option>'; }).join("");
    if (!isCli && model) {
      var first = (picked.models || [])[0] || "";
      model.value = first;
      model.placeholder = first || (picked.kind === "server" ? "Model from the server" : "gpt-4o-mini");
    }
    var picks = page.querySelector("#writer-model-picks");
    if (picks) picks.innerHTML = writerModelPicks(picked, model ? model.value : "");
    var serverModels = page.querySelector("#writer-server-models");
    if (serverModels) {
      var serverHtml = writerServerModelsHtml(picked);
      serverModels.innerHTML = serverHtml;
      serverModels.hidden = !serverHtml || picked.kind !== "server";
    }
    var hint = page.querySelector("#writer-provider-hint");
    if (hint) hint.textContent = writerHint(provider, Boolean(hub.writer && hub.writer.provider && hub.writer.provider !== "local"));
    var title = page.querySelector("#writer-provider-name");
    if (title) title.textContent = tool ? (HUB_CLI_LABELS[tool] || tool) : picked.label;
    var badge = page.querySelector("#writer-provider-badge");
    if (badge) badge.innerHTML = hubProviderTag(provider);
    var base = page.querySelector("#writer-base-url");
    if (base) base.placeholder = picked.base || "https://…/v1";
    var keyNote = page.querySelector("#writer-api-key-note");
    var keyInput = page.querySelector("#writer-api-key");
    var savedKey = Boolean(hub.settings && hub.settings.writer_api_key_set && hub.settings.writer_provider === provider);
    if (keyNote) keyNote.textContent = savedKey ? "Saved for this provider; leave blank to keep it." : picked.kind === "api" ? "Needed for this provider. Protected by Windows for your account." : "Optional for a local server. Protected by Windows for your account.";
    if (keyInput) {
      keyInput.value = "";
      keyInput.placeholder = savedKey ? "Saved" : "sk-…";
    }
    var saveRow = page.querySelector("[data-writer-save-row]");
    if (saveRow) saveRow.hidden = picked.kind === "builtin";
    var savedState = page.querySelector("#writer-provider-state");
    if (savedState) savedState.textContent = "";
    if (key === "cli:other" && commandInput) commandInput.focus();
  }

  function bindWriter(page) {
    bindSwitches(page, async function (key) {
      if (key === "writer" && hub.settings && hub.settings.writer) {
        try {
          await api("/write/prepare", { method: "POST" });
          await hubLoadWriter(true);
        } catch (error) { reportError(error); }
      }
      if (hub.route === "writer") paintWriter(page);
    });
    var saveEngine = page.querySelector("#writer-provider-save");
    if (saveEngine) saveEngine.addEventListener("click", async function () {
      function value(id) { var node = page.querySelector(id); return node ? node.value.trim() : ""; }
      var provider = value("#writer-provider") || "local";
      var changes = { writer: true, writer_provider: provider, writer_base_url: value("#writer-base-url"), writer_model: value("#writer-model"), writer_command: value("#writer-command"), writer_context_window: Math.max(0, Number(value("#writer-context")) || 0), writer_vision: value("#writer-vision") || "auto" };
      if (provider === "cli" && changes.writer_model && (/\s/.test(changes.writer_model) || changes.writer_model.charAt(0) === "-")) {
        reportError(new Error("The model name cannot have spaces or start with a dash."));
        return;
      }
      var key = value("#writer-api-key");
      if (key) changes.writer_api_key = key;
      try {
        await saveSettings(changes);
        await hubLoadWriter(true);
        paintWriter(page);
        var savedState = page.querySelector("#writer-provider-state");
        if (savedState) savedState.textContent = "Saved.";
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
            .then(function () { return hubLoadWriter(true); })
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
          row.classList.toggle("is-on", on);
          row.setAttribute("aria-pressed", on ? "true" : "false");
        });
      });
      setup.addEventListener("input", function (event) {
        var target = event.target;
        if (!target || !target.id) return;
        var model = page.querySelector("#writer-model");
        var tool = (page.querySelector("#writer-command") || {}).value || "";
        if (target.id === "writer-cli-search") {
          writerCliQuery = target.value;
          var list = page.querySelector("#writer-cli-list");
          if (list) list.innerHTML = hubCliModelRowsHtml(tool, model ? model.value : "", writerCliQuery, writerCliFree);
        } else if (target.id === "writer-cli-manual") {
          if (model) model.value = target.value.trim();
          page.querySelectorAll("#writer-cli-list [data-cli-model]").forEach(function (row) {
            var on = (row.dataset.cliModel || "") === (model ? model.value : "");
            row.classList.toggle("is-on", on);
            row.setAttribute("aria-pressed", on ? "true" : "false");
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
      page.querySelectorAll("[data-writer-model-pick]").forEach(function (other) {
        other.setAttribute("aria-pressed", other === button ? "true" : "false");
      });
    });
    var modelInput = page.querySelector("#writer-model");
    if (modelInput) modelInput.addEventListener("input", function () {
      page.querySelectorAll("[data-writer-model-pick]").forEach(function (button) {
        button.setAttribute("aria-pressed", button.dataset.writerModelPick === modelInput.value.trim() ? "true" : "false");
      });
    });
    var localSearch = page.querySelector("#writer-local-search");
    if (localSearch) localSearch.addEventListener("input", function () {
      var query = localSearch.value.trim().toLowerCase();
      var shown = 0;
      page.querySelectorAll("#writer-local-rows .model-row").forEach(function (row) {
        var hit = !query || (row.dataset.modelSearch || "").indexOf(query) !== -1;
        row.hidden = !hit;
        if (hit) shown += 1;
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
    var pointers = page.querySelector("#writer-pointers");
    if (pointers) pointers.addEventListener("change", async function () {
      try { await saveSettings({ annotation_seconds: Number(pointers.value) }); } catch (error) { reportError(error); }
    });
    var cursorSpeed = page.querySelector("#writer-cursor-speed");
    if (cursorSpeed) cursorSpeed.addEventListener("change", async function () {
      try { await saveSettings({ cursor_speed: cursorSpeed.value }); } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-writer-use]", async function (button) {
      try {
        await saveSettings({ writer: true, writer_provider: "local", writer_model: "", writer_base_url: "" });
        await api("/write/use", { method: "POST", body: JSON.stringify({ id: button.dataset.writerUse }) });
        await Promise.all([hubLoadWriter(true), hubLoadModels(true).catch(function () { return null; })]);
        paintWriter(page);
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-writer-install]", async function (button) {
      try {
        await api("/write/install", { method: "POST", body: JSON.stringify({ id: button.dataset.writerInstall }) });
        await Promise.all([hubLoadWriter(true), hubLoadModels(true).catch(function () { return null; })]);
        paintWriter(page);
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-vision-install]", async function (button) {
      try {
        await api("/eyes/vision/install", { method: "POST", body: JSON.stringify({ id: button.dataset.visionInstall }) });
        await writerLoadExtras();
        paintWriter(page);
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-writer-cancel]", async function () {
      try {
        await api("/write/cancel", { method: "POST" });
        await Promise.all([hubLoadWriter(true), hubLoadModels(true).catch(function () { return null; })]);
        paintWriter(page);
      } catch (error) { reportError(error); }
    });
    var prepare = page.querySelector("#writer-prepare");
    if (prepare) prepare.addEventListener("click", async function () {
      try {
        prepare.disabled = true;
        prepare.textContent = "Preparing…";
        await api("/write/prepare", { method: "POST" });
        await hubLoadWriter(true);
        paintWriter(page);
      } catch (error) {
        prepare.disabled = false;
        prepare.innerHTML = icon("refresh", 12) + " Start AI Writer";
        reportError(error);
      }
    });
    bindWriterTry(page);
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
