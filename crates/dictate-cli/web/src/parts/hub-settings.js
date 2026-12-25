  var settingsTab = "overview";

  async function bootSettings() {
    var page = document.getElementById("page");
    var results = await Promise.allSettled([
      hubLoadSettings(true),
      api("/api/diagnostics"),
      api("/eyes/vision"),
      api("/history?limit=1"),
      api("/health/perf"),
      api("/doctor"),
      api("/egress").catch(function () { return null; })
    ]);
    if (!hub.settings) throw results[0].reason;
    hub.diagnostics = results[1].status === "fulfilled" ? results[1].value : null;
    hub.vision = results[2].status === "fulfilled" ? results[2].value : null;
    hub.lastDictation = results[3].status === "fulfilled" && Array.isArray(results[3].value) ? results[3].value[0] || null : null;
    hub.perf = results[4].status === "fulfilled" ? results[4].value : null;
    hub.doctor = results[5].status === "fulfilled" ? results[5].value : null;
    hub.egress = results[6] && results[6].status === "fulfilled" ? results[6].value : null;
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
      '<button type="button" class="btn btn-sm" id="settings-reveal">' + icon("folder", 12) + " Show folder</button></div></div>" +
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

  function doctorCheck(label) {
    var checks = (hub.doctor && hub.doctor.checks) || [];
    return checks.filter(function (check) { return check.label === label; })[0] || null;
  }

  function settingsHealthHtml(settings, diag) {
    var voiceReady = Boolean(diag.ready);
    var engineName = (diag.engine || settings.engine) === "echo" ? "Echo" : "On-device";
    var voiceName = engineName + " · " + (diag.stt || settings.stt ? friendlyStt() : "No voice model");
    var installedCount = Number(diag.models_installed || 0);
    var voiceNote = voiceReady ? voiceName + (installedCount > 1 ? " · " + installedCount + " voice models installed" : "") : "Not ready. Open Dictation to download a voice model.";
    var writer = diag.writer || {};
    var writerReady = Boolean(writer.ready);
    var writerName = [writer.provider_label || writer.provider || "AI provider", writer.model].filter(Boolean).join(" · ");
    var writerNote = writerReady ? writerName : (writer.error || "No model or key yet. Choose a local model, Ollama, an API key or a CLI.");
    var actions = Boolean(settings.writer_actions);
    var consent = Boolean(settings.screen_memory_consent);
    var screenMemory = Boolean(settings.screen_memory && consent);
    function healthRow(ok, tone, title, text, href, link) {
      return '<div class="row"><span class="dot ' + tone + '" aria-hidden="true"></span><div class="row-text"><strong>' + esc(title) + '</strong><span>' + esc(text) + '</span></div><div class="row-end"><a class="btn btn-sm" href="' + href + '">' + esc(link) + "</a></div></div>";
    }
    var vision = hub.vision || {};
    var visionRows = vision.profiles || [];
    var visionSelected = visionRows.filter(function (row) { return row.id === vision.selected; })[0] || null;
    var visionInstalled = Boolean(visionSelected || visionRows.some(function (row) { return row.installed; }));
    var visionOff = (settings.writer_vision || "") === "off";
    var visionNote = visionOff ? "Off. Murmur reads screen text with Windows only and starts no vision helper." : visionInstalled ? (visionSelected ? visionSelected.name : "A vision helper") + " is installed. It loads only when Murmur needs to look at a screen." : "Not installed yet. It installs on its own with AI Writer, or start it on the AI Writer page.";
    var mic = String(diag.microphone || settings.microphone || "").trim();
    var micCheck = doctorCheck("Microphone");
    var micOk = micCheck ? Boolean(micCheck.ok) : Boolean(mic);
    var micText = micCheck ? micCheck.detail : mic ? "Using \"" + mic + "\". Pick another one on the Dictation page." : "Murmur could not check the microphone yet. Open Dictation to pick one.";
    var windowCheck = doctorCheck("Window in front");
    var windowOk = Boolean(windowCheck && windowCheck.ok);
    var windowText = windowCheck ? windowCheck.detail : "Murmur could not check the window in front yet. Open Murmur to try again.";
    var screenText = screenMemory
      ? "On. Murmur keeps the last 30 frames of the display where the front window is in memory only, and pauses while a password manager window is visible."
      : consent ? "Off. Murmur captures the screen only when you ask a screen question."
      : "Off until you allow it. Answer the card on Home, or turn it on on the AI Writer page.";
    var last = hub.lastDictation || diag.last_dictation || null;
    var lastText = last && last.text ? "\"" + String(last.text).slice(0, 90) + (String(last.text).length > 90 ? "…" : "") + "\"" : "";
    var lastNote = last ? "Last dictation" + (last.app ? " in " + last.app : "") + ": " + lastText : "No dictation yet. Press Ctrl+Alt+D and speak.";
    return healthRow(voiceReady, voiceReady ? "is-ok" : "is-bad", "Voice engine", voiceNote, "#/dictate", "Open Dictation") +
      healthRow(micOk, micOk ? "is-ok" : "is-bad", "Microphone", micText, "#/dictate", "Open Dictation") +
      healthRow(Boolean(last), last ? "is-ok" : "is-off", "Last dictation", lastNote, "#/history", "Open History") +
      healthRow(writerReady, writerReady ? "is-ok" : "is-bad", "AI Writer & Murmur", writerNote, "#/writer", "Open AI Writer") +
      healthRow(windowOk, windowOk ? "is-ok" : "is-off", "Window in front", windowText, "#/companion", "Open Murmur") +
      '<div class="row"><span class="dot ' + (actions ? "is-ok" : "is-off") + '" aria-hidden="true"></span><div class="row-text"><strong>Murmur actions</strong><span>' + (actions ? "Clicking, typing and screen notes are on. Murmur still asks before anything you did not name." : "Clicking and typing are off. Turn them on in AI Writer to let Murmur act in apps.") + '</span></div><div class="row-end"><a class="btn btn-sm" href="#/writer">Open AI Writer</a></div></div>' +
      healthRow(screenMemory, screenMemory ? "is-ok" : "is-off", "Screen memory", screenText, consent ? "#/writer" : "#/home", consent ? "Open AI Writer" : "Open Home") +
      healthRow(visionInstalled && !visionOff, visionInstalled && !visionOff ? "is-ok" : "is-off", "Screen vision", visionNote, "#/writer", "Open AI Writer");
  }

  function perfRow(label, key) {
    var row = hub.perf && hub.perf[key];
    if (!row || !row.count) return aboutRow(label, "No samples yet");
    var range = typeof row.min === "number" ? " · Low " + row.min + " ms · High " + row.max + " ms · Mean " + row.mean + " ms" : "";
    return aboutRow(label, "Median " + row.p50 + " ms · P95 " + row.p95 + " ms" + range + " · " + row.count + (row.count === 1 ? " sample" : " samples"));
  }

  function settingsSpeedHtml() {
    var perf = hub.perf || {};
    var capture = { duplication: "Screen duplication (DXGI)", gdi_fallback: "GDI fallback", idle: "Not running" }[perf.dxgi_mode] || "Not running";
    return '<div class="section-pad"><dl class="kv">' +
      perfRow("Speech to text", "stt_ms") +
      perfRow("Cleanup", "cleanup_ms") +
      perfRow("Dictation end to end", "total_ms") +
      perfRow("First word from the AI", "llm_ttft_ms") +
      perfRow("Context before the first step", "context_ms") +
      perfRow("Reading window controls", "uia_ms") +
      perfRow("Reading text on screen", "ocr_ms") +
      perfRow("Voice reflexes", "reflex_ms") +
      aboutRow("Screen capture", capture) +
      '</dl><p class="note">Measured on this computer since Murmur started. Nothing here is an estimate.</p></div>';
  }

  function settingsDoctorHtml() {
    return '<div class="section-pad"><div class="actions-row"><button type="button" class="btn btn-sm btn-primary" id="settings-doctor-run">' + icon("refresh", 12) + ' Run health check</button></div><div id="settings-doctor-result"></div><p class="note">The same check as murmur doctor, run again on demand.</p></div>';
  }

  function settingsScreenHtml() {
    return '<div class="section-pad"><p class="note">Murmur can see the screen: it captures the display where the front window is, including other windows on that display. Screen capture pauses while a password manager window or a Windows security prompt is visible on the captured screen. Frames stay in memory on this PC and are never saved. In local mode screen data never leaves this PC. A cloud screen question sends the image to the provider you chose.</p></div>';
  }

  function settingsEgressHtml() {
    var row = hub.egress;
    if (!row) return '<div class="section-pad"><p class="note">Murmur could not read what leaves this PC. Restart Murmur and try again.</p></div>';
    var provider = row.provider || "local";
    var leaves = (row.leaves_this_pc || []).join(", ");
    return '<div class="section-pad"><dl class="kv">' +
      aboutRow("Provider", provider) +
      aboutRow("Leaves this PC now", leaves || "Nothing") +
      aboutRow("Local speech", row.local_speech_stays_local ? "Stays on this PC" : "Overridden") +
      '</dl><p class="note">' + esc(row.detail || "") + '</p></div>';
  }

  function settingsMemoryHtml() {
    return '<div class="row"><div class="row-text"><strong>Forget Murmur\'s memory</strong><span>Clears dictation history, notes, Murmur task memory and task history, learned recipes, reminders, screen memory and recent actions. Settings, vocabulary and saved phrases stay.</span></div><div class="row-end">' +
      '<button type="button" class="btn btn-sm btn-ghost" id="settings-forget">Forget memory</button><span class="row-val" id="settings-forget-state"></span></div></div>';
  }

  function settingsPanel(name, active, body) {
    return '<div class="tab-panel" data-settings-panel="' + name + '"' + (name === active ? "" : " hidden") + ">" + body + "</div>";
  }

  function paintSettings(page) {
    var settings = hub.settings || {};
    var diag = hub.diagnostics || {};
    var modelsDir = diag.models_dir || settings.models_dir || "";
    var tabs = [["overview", "Overview"], ["system", "System"], ["privacy", "Privacy"], ["about", "About & updates"]];
    page.innerHTML =
      pageHead("Settings", "System, privacy and updates for this computer. Daily choices live on the Murmur, AI Writer and Dictation pages.", null) +
      tabStrip(tabs, settingsTab, "data-settings-tab") +
      settingsPanel("overview", settingsTab,
        section("Health check", "What is ready right now on this computer. Each row links to where you change it.", settingsHealthHtml(settings, diag)) +
        section("Speed on this PC", "Real times from this computer, not estimates. They fill in as you use Murmur.", settingsSpeedHtml()) +
        section("Full health check", "Each row says what is ready and names the fix for what is not.", settingsDoctorHtml())) +
      settingsPanel("system", settingsTab,
        section("Startup", "How Murmur starts with Windows.",
          switchRow("Run at login", "autostart", Boolean(settings.autostart), "Start Murmur when you sign in to Windows.") +
          switchRow("Start hidden in tray", "start_hidden", Boolean(settings.start_hidden), "Keep the window hidden until you open it.")) +
        section("Storage", "Where models live and the token for gated downloads.", settingsStorageHtml(settings, modelsDir)) +
        section("Engine", null,
          '<details class="adv"><summary>Advanced engine settings<span class="adv-state">Only if something sounds wrong</span></summary><div class="adv-body">' +
          '<p class="note">You do not need to change these. They only matter if something sounds wrong.</p>' +
          settingsEngineHtml(settings) + "</div></details>")) +
      settingsPanel("privacy", settingsTab,
        section("What leaves this PC", "The provider and data that leave this computer right now. In local mode the list is empty.", settingsEgressHtml()) +
        section("Screens", "How Murmur captures the screen, and when it stops.", settingsScreenHtml()) +
        section("Memory", "What Murmur remembers between requests, kept on this PC.", settingsMemoryHtml())) +
      settingsPanel("about", settingsTab,
        section("About & updates", "Version, update channel and diagnostics.", settingsAboutHtml(settings, diag)));

    bindSettings(page);
    renderUpdateSlots();
  }

  function bindSettings(page) {
    bindChoice(page, "[data-settings-tab]", function (button) {
      settingsTab = button.dataset.settingsTab;
      showTabPanel(page, "data-settings-tab", "data-settings-panel", settingsTab);
    });
    bindTabKeys(page, "data-settings-tab");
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
    var forget = page.querySelector("#settings-forget");
    if (forget) {
      var forgetTimer = 0;
      forget.addEventListener("click", async function () {
        var state = page.querySelector("#settings-forget-state");
        if (forget.dataset.armed !== "1") {
          forget.dataset.armed = "1";
          forget.textContent = "Confirm forget";
          forget.classList.add("is-danger");
          if (state) state.textContent = "Click again to clear.";
          forgetTimer = setTimeout(function () {
            forget.dataset.armed = "0";
            forget.textContent = "Forget memory";
            forget.classList.remove("is-danger");
            if (state) state.textContent = "";
          }, 3200);
          return;
        }
        clearTimeout(forgetTimer);
        forget.dataset.armed = "0";
        forget.textContent = "Forget memory";
        forget.classList.remove("is-danger");
        try {
          await api("/memory/clear", { method: "POST" });
          hub.history = [];
          hub.lastDictation = null;
          if (hub.notes) hub.notes = [];
          paintSettings(page);
          var note = page.querySelector("#settings-forget-state");
          if (note) note.textContent = "Memory cleared.";
        } catch (error) { reportError(error); if (state) state.textContent = ""; }
      });
    }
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
    var doctorRun = page.querySelector("#settings-doctor-run");
    if (doctorRun) doctorRun.addEventListener("click", async function () {
      var box = page.querySelector("#settings-doctor-result");
      try {
        var report = await api("/doctor");
        var rows = (report.checks || []).map(function (check) {
          return '<div class="row"><div class="row-text"><strong>' + esc(check.label) + "</strong><span>" + esc(check.detail) + '</span></div><span class="row-val">' + (check.ok ? "Ready" : "Fix this") + "</span></div>";
        }).join("");
        if (box) box.innerHTML = rows + '<p class="note">' + (report.ok ? "Everything is ready." : String(report.failed || 0) + " thing(s) need attention.") + "</p>";
      } catch (error) { reportError(error); }
    });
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
