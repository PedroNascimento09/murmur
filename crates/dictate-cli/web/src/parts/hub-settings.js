  async function bootSettings() {
    var page = document.getElementById("page");
    var results = await Promise.allSettled([
      hubLoadSettings(true),
      api("/api/diagnostics"),
      api("/eyes/vision"),
      api("/history?limit=1")
    ]);
    if (!hub.settings) throw results[0].reason;
    hub.diagnostics = results[1].status === "fulfilled" ? results[1].value : null;
    hub.vision = results[2].status === "fulfilled" ? results[2].value : null;
    hub.lastDictation = results[3].status === "fulfilled" && Array.isArray(results[3].value) ? results[3].value[0] || null : null;
    paintSettings(page);
  }

  function selectField(label, key, options, current) {
    return (
      '<label class="field"><span>' + esc(label) + '</span><select class="input select" data-setting-select="' + esc(key) + '">' +
      options.map(function (pair) { return '<option value="' + esc(pair[0]) + '"' + (pair[0] === current ? " selected" : "") + ">" + esc(pair[1]) + "</option>"; }).join("") +
      "</select></label>"
    );
  }

  function numberField(label, key, value) {
    return '<label class="field"><span>' + esc(label) + '</span><input class="input" type="number" data-setting-number="' + esc(key) + '" value="' + esc(value == null ? "" : value) + '" /></label>';
  }

  function aboutRow(label, value) {
    return "<div><dt>" + esc(label) + "</dt><dd>" + esc(value || "—") + "</dd></div>";
  }

  function settingsEngineHtml(settings) {
    return (
      '<div class="section-pad"><div class="field-grid">' +
      selectField("Inference", "inference", [["auto", "Auto"], ["cuda", "CUDA"], ["directml", "DirectML"], ["vulkan", "Vulkan"], ["cpu", "CPU"]], settings.inference || "auto") +
      selectField("Voice activity", "vad", [["silero", "Silero"], ["energy", "Energy"], ["off", "Off"]], settings.vad || "silero") +
      "</div>" +
      '<div class="field-grid">' +
      numberField("Unload after (seconds idle)", "unload", settings.unload) +
      numberField("Block seconds (long audio)", "chunk", settings.chunk) +
      numberField("Quiet threshold (dB)", "silence_db", settings.silence_db) +
      numberField("Hold threshold (ms)", "hold_threshold_ms", settings.hold_threshold_ms) +
      numberField("Keep history for (days)", "history_days", settings.history_days) +
      numberField("Keep at most (0 keeps all)", "history_keep", settings.history_keep) +
      '</div><div class="actions-row settings-save"><button type="button" class="btn btn-sm btn-primary" id="settings-advanced-save">Save engine settings</button><span class="row-val" id="settings-engine-state"></span></div></div>'
    );
  }

  function settingsStorageHtml(settings, modelsDir) {
    return (
      '<div class="row"><div class="row-text"><strong>Models folder</strong><span class="row-val">' + esc(modelsDir || "Not known yet") + '</span></div><div class="row-end">' +
      '<button type="button" class="btn btn-sm" id="settings-reveal">' + icon("folder", 12) + " Reveal</button></div></div>" +
      '<div class="row"><div class="row-text"><strong>Hugging Face read token</strong><span>' + (settings.hf_token_set ? "A token is stored on this computer." : "Needed only for gated model downloads.") + '</span></div><div class="row-end">' +
      '<input class="input input-sm settings-token" type="password" id="settings-hf" placeholder="' + (settings.hf_token_set ? "A token is stored" : "hf_…") + '" autocomplete="off" aria-label="Hugging Face read token" />' +
      '<button type="button" class="btn btn-sm" id="settings-hf-save">Save</button><span class="row-val" id="settings-hf-state"></span></div></div>'
    );
  }

  function settingsAboutHtml(settings, diag) {
    return (
      '<div class="row"><div class="row-text"><strong>First-time setup</strong><span>Walk through the microphone, voice model and Murmur steps again.</span></div><div class="row-end">' +
      '<button type="button" class="btn btn-sm" id="settings-setup">' + icon("refresh", 12) + " Run setup again</button></div></div>" +
      '<div class="row"><div class="row-text"><strong>Version</strong><span class="row-val">Installed: ' + esc(hubVersionLabel()) + '</span></div><div class="row-end">' +
      '<button type="button" class="btn btn-sm" id="settings-update-check">' + icon("refresh", 12) + ' Check for updates</button></div></div>' +
      '<div class="row"><div class="row-text"><strong>Update channel</strong><span>Stable gets finished releases. Beta gets early builds first.</span></div><div class="row-end"><div class="seg" role="group" aria-label="Update channel">' + choiceButtons([["stable", "Stable"], ["beta", "Beta"]], settings.update_channel || "stable", "data-update-channel") + '</div></div></div>' +
      '<div class="row"><div class="row-text"><strong>Previous version</strong><span>Go back to the version from before the last update. This restarts Murmur.</span></div><div class="row-end"><button type="button" class="btn btn-sm" id="settings-update-rollback">Restore previous version</button></div></div>' +
      '<div class="section-pad"><span class="row-val" id="settings-update-note"></span><div class="update-slot" data-update-slot="settings"></div></div>' +
      '<details class="adv"><summary>Diagnostics<span class="adv-state">' + esc(diag.engine || settings.engine || "system details") + '</span></summary><div class="adv-body"><dl class="kv">' +
      aboutRow("Version", hubVersionLabel()) +
      aboutRow("Engine", diag.engine || settings.engine || "") +
      aboutRow("Speech model", diag.stt || settings.stt || "") +
      aboutRow("Language", hubLanguageName(diag.language || settings.from || "")) +
      aboutRow("Data folder", diag.data_dir || "") +
      aboutRow("Port", String(settings.port || "")) +
      "</dl></div></details>"
    );
  }

  function settingsFindHtml() {
    var rows = [
      ["Change the shortcut keys", "The Shortcuts page lists every shortcut and records a new one when you click it.", "#/shortcuts", "Open Shortcuts"],
      ["Change language, microphone or how words land", "The Dictation page holds the voice model, language, insert method and dictation options.", "#/dictate", "Open Dictation"],
      ["Fix filler words, tone or rewrites", "The Cleanup page holds cleanup switches, your vocabulary and saved phrases.", "#/post", "Open Cleanup"],
      ["Pick the AI, model or API key", "The AI Writer page holds local models, API keys, CLIs, screen vision and Murmur actions.", "#/writer", "Open AI Writer"],
      ["Show or hide the Dot, or change its look", "The Murmur Co-Pilot page picks the Dot character and screen edge, and explains how Murmur starts.", "#/companion", "Open Murmur"]
    ];
    return rows.map(function (row) {
      return '<div class="row"><div class="row-text"><strong>' + esc(row[0]) + '</strong><span>' + esc(row[1]) + '</span></div><div class="row-end"><a class="btn btn-sm" href="' + row[2] + '">' + esc(row[3]) + "</a></div></div>";
    }).join("");
  }

  function settingsHealthHtml(settings, diag) {
    var voiceReady = Boolean(diag.ready);
    var voiceName = (diag.engine || settings.engine || "voice engine") + " · " + (diag.stt || settings.stt || "no voice model");
    var voiceNote = voiceReady ? voiceName + (diag.models_installed != null ? " · " + diag.models_installed + " of " + (diag.models_total || diag.models_installed) + " speech models installed" : "") : "Not ready. Open Dictation to download a voice model.";
    var writer = diag.writer || {};
    var writerReady = Boolean(writer.ready);
    var writerName = [writer.provider_label || writer.provider || "AI provider", writer.model].filter(Boolean).join(" · ");
    var writerNote = writerReady ? writerName : (writer.error || "No model or key yet. Choose a local model, Ollama, an API key or a CLI.");
    var actions = Boolean(settings.writer_actions);
    var screenMemory = Boolean(settings.screen_memory);
    function healthRow(ok, tone, title, text, href, link) {
      return '<div class="row"><span class="dot ' + tone + '" aria-hidden="true"></span><div class="row-text"><strong>' + esc(title) + '</strong><span>' + esc(text) + '</span></div><div class="row-end"><a class="btn btn-sm" href="' + href + '">' + esc(link) + "</a></div></div>";
    }
    var vision = hub.vision || {};
    var visionInstalled = (vision.profiles || []).some(function (row) { return row.installed; });
    var visionNote = visionInstalled ? "Installed. Murmur can look at screens, pictures and video on this computer." : "Not installed yet. It installs on its own with AI Writer, or start it on the AI Writer page.";
    var mic = String(diag.microphone || settings.microphone || "").trim();
    var micNote = mic ? "Using \"" + mic + "\". Pick another one on the Dictation page." : "Using the system default microphone. Pick another one on the Dictation page.";
    var last = hub.lastDictation || diag.last_dictation || null;
    var lastText = last && last.text ? "\"" + String(last.text).slice(0, 90) + (String(last.text).length > 90 ? "…" : "") + "\"" : "";
    var lastNote = last ? "Last dictation" + (last.app ? " in " + last.app : "") + ": " + lastText : "No dictation yet. Press Ctrl+Alt+D and speak.";
    return healthRow(voiceReady, voiceReady ? "is-ok" : "is-bad", "Voice engine", voiceNote, "#/dictate", "Open Dictation") +
      healthRow(true, "is-ok", "Microphone", micNote, "#/dictate", "Open Dictation") +
      healthRow(Boolean(last), last ? "is-ok" : "is-off", "Last dictation", lastNote, "#/history", "Open History") +
      healthRow(writerReady, writerReady ? "is-ok" : "is-bad", "AI Writer & BYOM", writerNote, "#/writer", "Open AI Writer") +
      healthRow(true, "is-ok", "Overlay & permissions", "On-screen notes, circles and click-through overlays are built in. Windows asks for the microphone on first use; for apps run as administrator, start Murmur as administrator too.", "#/companion", "Open Murmur") +
      '<div class="row"><span class="dot ' + (actions ? "is-ok" : "is-off") + '" aria-hidden="true"></span><div class="row-text"><strong>Murmur actions</strong><span>' + (actions ? "Clicking, typing and screen notes are on. Murmur still asks before anything you did not name." : "Clicking and typing are off. Turn them on in AI Writer to let Murmur act in apps.") + '</span></div><div class="row-end"><a class="btn btn-sm" href="#/writer">Open AI Writer</a></div></div>' +
      healthRow(screenMemory, screenMemory ? "is-ok" : "is-off", "Screen memory", screenMemory ? "On. Murmur keeps the last 30 frames of the front window in memory only, for screen questions." : "Off. Murmur captures the screen only when you ask a screen question.", "#/writer", "Open AI Writer") +
      healthRow(visionInstalled, visionInstalled ? "is-ok" : "is-off", "Screen vision", visionNote, "#/writer", "Open AI Writer");
  }

  function paintSettings(page) {
    var settings = hub.settings || {};
    var diag = hub.diagnostics || {};
    var modelsDir = diag.models_dir || settings.models_dir || "";
    page.innerHTML =
      pageHead("Settings", "Everything that keeps Murmur running. Daily choices live on the Murmur, AI Writer and Dictation pages.", null) +
      section("Where to change things", "The five places people look for most. Each one opens the page that changes it.", settingsFindHtml()) +
      section("Health check", "What is ready right now on this computer. Each row links to where you change it.", settingsHealthHtml(settings, diag)) +
      section("Startup", null,
        switchRow("Run at login", "autostart", Boolean(settings.autostart), "Start Murmur when you sign in to Windows.") +
        switchRow("Start hidden in tray", "start_hidden", Boolean(settings.start_hidden), "Keep the window hidden until you open it.")) +
      section("Engine", null,
        '<details class="adv"><summary>Advanced engine settings<span class="adv-state">Only if something sounds wrong</span></summary><div class="adv-body">' +
        '<p class="note">You do not need to change these. They only matter if something sounds wrong.</p>' +
        settingsEngineHtml(settings) + "</div></details>") +
      section("Storage", null, settingsStorageHtml(settings, modelsDir)) +
      section("About & updates", null, settingsAboutHtml(settings, diag));

    bindSettings(page);
    renderUpdateSlots();
  }

  function bindSettings(page) {
    page.querySelectorAll("input[data-setting]").forEach(function (input) {
      input.addEventListener("change", async function () {
        var key = input.dataset.setting;
        try {
          if (key === "autostart") {
            await api("/autostart", { method: "POST", body: JSON.stringify({ on: input.checked }) });
            await hubLoadSettings(false);
          } else {
            var body = {};
            body[key] = input.checked;
            await saveSettings(body);
          }
        } catch (error) {
          input.checked = !input.checked;
          reportError(error);
        }
      });
    });
    page.querySelectorAll("select[data-setting-select]").forEach(function (select) {
      select.addEventListener("change", async function () {
        var body = {};
        body[select.dataset.settingSelect] = select.value;
        try {
          await saveSettings(body);
        } catch (error) {
          reportError(error);
          await hubLoadSettings(false).catch(function () {});
          paintSettings(page);
        }
      });
    });
    var save = page.querySelector("#settings-advanced-save");
    if (save) save.addEventListener("click", async function () {
      var body = {};
      page.querySelectorAll("input[data-setting-number]").forEach(function (input) {
        var raw = input.value.trim();
        if (raw === "") return;
        var value = Number(raw);
        if (!isFinite(value)) return;
        body[input.dataset.settingNumber] = value;
      });
      try {
        await saveSettings(body);
        var state = page.querySelector("#settings-engine-state");
        if (state) state.textContent = "Saved.";
      } catch (error) { reportError(error); }
    });
    var reveal = page.querySelector("#settings-reveal");
    if (reveal) reveal.addEventListener("click", function () {
      var diag = hub.diagnostics || {};
      revealFolder(diag.models_dir || (hub.settings && hub.settings.models_dir) || "");
    });
    var hfSave = page.querySelector("#settings-hf-save");
    if (hfSave) hfSave.addEventListener("click", async function () {
      var field = page.querySelector("#settings-hf");
      try {
        await api("/huggingface", { method: "POST", body: JSON.stringify({ token: field ? field.value.trim() : "" }) });
        await hubLoadSettings(true);
        var state = page.querySelector("#settings-hf-state");
        if (state) state.textContent = "Saved.";
        if (field) field.value = "";
      } catch (error) { reportError(error); }
    });
    page.querySelectorAll("[data-update-channel]").forEach(function (button) {
      button.addEventListener("click", async function () {
        try {
          await saveSettings({ update_channel: button.dataset.updateChannel });
          page.querySelectorAll("[data-update-channel]").forEach(function (other) {
            other.setAttribute("aria-pressed", other === button ? "true" : "false");
          });
          hubCheckUpdate(true);
        } catch (error) { reportError(error); }
      });
    });
    var rollback = page.querySelector("#settings-update-rollback");
    if (rollback) rollback.addEventListener("click", function () { hubUpdateRollback(); });
    var check = page.querySelector("#settings-update-check");
    if (check) check.addEventListener("click", function () { hubCheckUpdate(true); });
    var setup = page.querySelector("#settings-setup");
    if (setup) setup.addEventListener("click", async function () {
      try {
        await saveSettings({ onboarding_done: false });
        welcome.step = 0;
        welcome.note = "";
        location.hash = "#/welcome";
      } catch (error) { reportError(error); }
    });
  }
