  function writerPickKey(provider, command) {
    if (provider !== "cli") return provider || "local";
    var value = String(command || "").trim();
    return HUB_CLI_TOOLS.indexOf(value) !== -1 ? "cli:" + value : "cli:other";
  }

  function writerModelPicks(row, selected) {
    var models = (row && row.models) || [];
    if (!models.length) return "";
    return models.map(function (model) {
      return '<button type="button" class="btn btn-sm" data-writer-model-pick="' + esc(model) + '" aria-pressed="' + (model === selected ? "true" : "false") + '">' + esc(model) + "</button>";
    }).join("");
  }

  function writerPercent(row) {
    var value = Number((row && row.progress) || 0);
    return Math.max(0, Math.min(100, Math.round(value * 100)));
  }

  function writerBar(percent, label) {
    var value = Math.max(0, Math.min(100, Math.round(Number(percent || 0))));
    return '<span class="progress" role="progressbar" aria-label="' + esc(label || "Downloading") + '" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + value + '"><span class="progress-bar" style="width:' + Math.max(value, 4) + '%"></span></span>';
  }

  function writerTransfer(row) {
    var have = bytesLabel(row && row.bytes);
    var total = Number((row && row.size) || 0);
    return total > 0 ? have + " of " + bytesLabel(total) : have + " downloaded";
  }

  function writerLocalRowsHtml(rows, activeId, busy, external) {
    if (!rows.length) return '<p class="empty">No Murmur models are listed.</p>';
    return rows.map(function (row) {
      var active = !external && row.id === activeId;
      var percent = writerPercent(row);
      var meta = row.installed ? bytesLabel(row.bytes) + " on disk" : bytesLabel(row.size) + " download";
      var detail = (row.note ? row.note + " · " : "") + meta + (row.licence ? " · " + row.licence : "");
      var search = [row.id, row.name, row.note || "", row.licence || "", row.vision ? "vision screenshots" : ""].join(" ").toLowerCase();
      var side;
      if (row.download) {
        side = '<span class="model-state">Installing · ' + percent + '%</span>' + writerBar(percent, "Downloading " + row.name) +
          '<span class="row-val">' + esc(writerTransfer(row)) + "</span>" +
          '<button type="button" class="btn btn-sm btn-ghost" data-writer-cancel>Cancel</button>';
      } else if (row.installed && active) {
        side = '<span class="model-state"><span class="dot is-ok" aria-hidden="true"></span>Active</span>';
      } else if (row.installed) {
        side = '<span class="model-state">Installed</span><button type="button" class="btn btn-sm" data-writer-use="' + esc(row.id) + '">Use</button>';
      } else {
        side = '<button type="button" class="btn btn-sm" data-writer-install="' + esc(row.id) + '"' + (busy ? ' disabled title="One download at a time"' : "") + ">" + icon("download", 12) + " Install</button>";
      }
      return (
        '<div class="model-row' + (active ? " is-active" : "") + '" data-model-search="' + esc(search) + '">' +
        '<div class="model-main"><strong>' + esc(row.name) + "</strong>" + hubLocalModelBadges(row) + "<span>" + esc(detail) + "</span></div>" +
        '<div class="model-side">' + side + "</div></div>"
      );
    }).join("");
  }

  function writerWhen(seconds) {
    var date = new Date(Number(seconds || 0) * 1000);
    return isNaN(date.getTime()) ? "" : date.toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" });
  }

  function writerRemindersHtml() {
    if (!writerReminders.length) return '<p class="empty">No reminders yet. Ask Murmur: "remind me in 20 minutes to call Ana".</p>';
    return '<div class="rows">' + writerReminders.map(function (row) {
      return '<div class="row"><div class="row-text"><strong>' + esc(row.text || "") + '</strong><span>' + esc(writerWhen(row.due)) + '</span></div>' +
        '<button type="button" class="btn btn-sm btn-ghost" data-reminder-cancel="' + esc(row.id) + '">Cancel</button></div>';
    }).join("") + "</div>";
  }

  var WRITER_ACTIONS = { click_control: "Pressed a control", type_text: "Typed text", press_key: "Pressed a key", scroll: "Scrolled", open: "Opened", focus_window: "Switched window", click_at: "Clicked", drag: "Dragged", run_command: "Ran a command", write_file: "Wrote a file", undo: "Undid a file change" };

  function writerActivityHtml() {
    var rows = writerActivity.entries || [];
    var list = rows.length ? '<div class="rows">' + rows.slice(0, 8).map(function (row) {
      var name = WRITER_ACTIONS[row.action] || row.action || "Action";
      var outcome = row.ok ? (row.result || "") : "Not done: " + (row.result || "");
      return '<div class="row"><div class="row-text"><strong>' + esc(name + (row.target ? ": " + row.target : "")) + '</strong><span>' + esc(outcome + " · " + writerWhen(row.at)) + '</span></div>' +
        '<span class="dot ' + (row.ok ? "is-ok" : "is-off") + '" aria-hidden="true"></span></div>';
    }).join("") + "</div>" : '<p class="empty">Nothing yet. What Murmur does and what you decline appears here.</p>';
    return '<div class="actions-row"><button type="button" class="btn btn-sm" id="writer-undo-file"' + (writerActivity.can_undo ? "" : " disabled") + '>Undo last file change</button>' +
      '<button type="button" class="btn btn-sm btn-ghost" id="writer-activity-refresh">Refresh</button></div>' + list;
  }

  function writerVisionSize(bytes) {
    var mb = Number(bytes || 0) / 1000000;
    return mb >= 1000 ? (mb / 1000).toFixed(1) + " GB" : Math.round(mb) + " MB";
  }

  function writerVisionModeRow(settings) {
    var mode = settings.writer_vision === "on" ? "on" : settings.writer_vision === "off" ? "off" : "auto";
    var options = [["auto", "Automatic (recommended)"], ["on", "Always on"], ["off", "Off"]].map(function (pair) {
      return '<option value="' + pair[0] + '"' + (pair[0] === mode ? " selected" : "") + ">" + pair[1] + "</option>";
    }).join("");
    return '<div class="row writer-vision-mode"><div class="row-text"><strong>When Murmur may use AI to look at the screen</strong><span>Automatic uses your writing AI\'s own vision first, then this local helper as a backup. Off uses Windows screen text reading only and starts no vision model.</span></div><select class="input select" id="writer-vision-mode" aria-label="When Murmur may use AI to look at the screen">' + options + "</select></div>";
  }

  function writerVisionHtml(vision, settings, state) {
    var mode = settings.writer_vision === "on" ? "on" : settings.writer_vision === "off" ? "off" : "auto";
    var writerName = (state && state.model) || hubActiveWriterName();
    var note = '<p class="writer-role-note"><strong>Separate from your writing AI' + (writerName ? " (" + esc(writerName) + ")" : "") + ".</strong> Your writing AI writes your words and does tasks in apps. It uses its own vision first when it has one. This local helper only reads images and screenshots when needed; it never writes or acts.</p>";
    var modeRow = writerVisionModeRow(settings);
    if (!vision) return note + modeRow + '<p class="empty">Screen vision is not configured right now.</p>';
    var rows = vision.profiles || [];
    var downloading = rows.filter(function (row) { return row.download; })[0] || null;
    var error = vision.error ? '<p class="note note-bad">' + esc(vision.error) + "</p>" : "";
    if (downloading) {
      var percent = writerPercent(downloading);
      var downloadingTier = downloading.tag ? downloading.tag + (downloading.ram_gb ? " · " + downloading.ram_gb + " GB RAM · " : " · ") : "";
      return note + modeRow + '<div class="vision-card" aria-label="Screen vision download">' +
        '<div class="vision-card-head"><span class="dot is-off" aria-hidden="true"></span><div class="row-text"><strong>Getting screen vision ready</strong><span>' + esc(downloading.name + " · " + downloadingTier + writerVisionSize(downloading.size) + " download") + "</span></div></div>" +
        '<div class="vision-progress"><span class="model-state">Installing · ' + percent + "%</span>" + writerBar(percent, "Downloading screen vision") + '<span class="row-val">' + esc(writerTransfer(downloading)) + "</span>" +
        '<button type="button" class="btn btn-sm btn-ghost" data-writer-cancel>Cancel</button></div>' +
        '<p class="note">It finishes on its own, stays on this computer and loads only when Murmur looks at a screen.</p></div>';
    }
    var chosen = String(vision.chosen || "");
    var selectedRow = rows.filter(function (row) { return row.id === vision.selected; })[0] || null;
    var running = Boolean(selectedRow && vision.ready && vision.active === selectedRow.id);
    var memory = Number(vision.ram_bytes || 0);
    var list = rows.map(function (row) {
      var tier = (row.tag || "") + (row.ram_gb ? " · " + row.ram_gb + " GB RAM · " : " · ") + writerVisionSize(row.size);
      var isSelected = Boolean(selectedRow && row.id === selectedRow.id);
      var isChosen = Boolean(chosen && row.id === chosen && row.installed);
      var isRunning = Boolean(vision.ready && vision.active === row.id);
      var action = "";
      if (isRunning) action = '<span class="model-state"><span class="dot is-ok" aria-hidden="true"></span>Running now</span>';
      else if (isChosen) action = '<span class="model-state">Chosen</span>';
      else if (isSelected) action = '<span class="model-state">' + (mode === "off" ? "Selected" : chosen ? "Automatic fallback" : "Automatic choice") + '</span>';
      else if (row.installed) action = '<button type="button" class="btn btn-sm" data-vision-use="' + esc(row.id) + '">Use this model</button>';
      else if (memory > 0 && memory < Number(row.ram_gb || 0) * 1000000000) action = '<span class="row-val">Needs ' + esc(String(row.ram_gb)) + " GB RAM</span>";
      else action = '<button type="button" class="btn btn-sm btn-primary" data-vision-install="' + esc(row.id) + '">' + icon("download", 12) + " Install</button>";
      return '<div class="vision-row"><div class="row-text"><strong>' + esc(row.name) + (row.recommended ? " " + hubPickBadge() : "") + "</strong><span>" + esc(tier + ". " + row.note) + "</span></div>" + action + "</div>";
    }).join("");
    var head;
    if (mode === "off") head = '<strong>AI screen vision is off</strong><span>Murmur uses Windows screen text reading only. It does not start the vision helper.</span>';
    else if (selectedRow) {
      var selectedNote = running ? "It is running now and stops after two idle minutes."
        : vision.loading ? "Starting now. It loads only when Murmur needs to look at a screen."
        : "Installed but not running now. It starts only when Murmur needs to look at an image, page or video, then stops after two idle minutes.";
      head = '<strong>' + esc(selectedRow.name) + (running ? " is running now" : " is selected for screen questions") + "</strong><span>" + esc(selectedNote) + "</span>";
    } else head = '<strong>No local screen vision helper yet</strong><span>' + esc("Murmur uses your writing AI's own vision when it has one, or Windows screen text reading. Install one below for local writing models and as a backup.") + "</span>";
    var dot = mode === "off" ? "is-off" : running ? "is-ok" : selectedRow ? "is-warn" : "is-off";
    var card = mode === "off" ? " is-off" : selectedRow ? " is-ready" : " is-waiting";
    var reset = chosen ? '<button type="button" class="btn btn-sm btn-ghost" id="writer-vision-auto">Use automatic choice</button>' : "";
    return note + modeRow + '<div class="vision-card' + card + '" aria-label="Screen vision helper">' +
      '<div class="vision-card-head"><span class="dot ' + dot + '" aria-hidden="true"></span><div class="row-text">' + head + "</div>" + reset + "</div>" +
      error + list +
      '<p class="note">Every screen vision model is open source, stays on this computer and needs the memory shown. Install more than one to switch between them.</p></div>';
  }

  function writerActiveDownloads() {
    var state = hub.writer || {};
    var list = [];
    var rows = (state.models && state.models.length) ? state.models : hubModelRows("llm");
    rows.forEach(function (row) {
      if (row.download) list.push({ kind: "writer", id: row.id, name: row.name, percent: writerPercent(row), bytes: row.bytes, size: row.size });
    });
    ((hub.vision && hub.vision.profiles) || []).forEach(function (row) {
      if (row.download) list.push({ kind: "vision", id: row.id, name: row.name, percent: writerPercent(row), bytes: row.bytes, size: row.size });
    });
    if (!list.length && state.download) {
      list.push({ kind: "writer", id: state.active || "", name: state.model || "AI model", percent: writerPercent(state), bytes: state.bytes || 0, size: 0 });
    }
    return list;
  }

  function writerBannerHtml(settings, state) {
    var status = writerStatus(settings, state);
    var busy = writerActiveDownloads();
    var progress = "";
    if (busy.length) {
      var job = busy[0];
      progress = '<div class="writer-transfer"><div class="transfer-head"><strong>' + esc(job.kind === "vision" ? "Installing screen vision" : "Installing " + job.name) + '</strong><span>' + job.percent + "% · " + esc(writerTransfer(job)) + "</span></div>" +
        writerBar(job.percent, "Downloading " + job.name) +
        '<button type="button" class="btn btn-sm btn-ghost" data-writer-cancel>Cancel</button></div>';
    } else if (state.loading) {
      progress = '<div class="writer-transfer"><div class="transfer-head"><strong>Starting the AI model</strong><span>This takes a few seconds.</span></div></div>';
    }
    var canStart = !state.ready || !status.on;
    var action = status.needsKey
      ? '<button type="button" class="btn btn-sm btn-primary" id="writer-focus-key">Add an API key</button>'
      : status.needsModel
        ? '<button type="button" class="btn btn-sm btn-primary" id="writer-focus-model">' + icon("download", 12) + " Choose a model</button>"
        : '<button type="button" class="btn btn-sm' + (canStart ? " btn-primary" : "") + '" id="writer-prepare"' + (state.loading ? " disabled" : "") + ">" + icon("refresh", 12) + (state.loading ? " Starting…" : canStart ? " Start AI Writer" : " Check again") + "</button>";
    return '<div class="strip-banner writer-status" aria-label="AI Writer status"><span class="dot ' + (state.ready && !status.bad ? "is-ok" : status.bad ? "is-bad" : "is-off") + '" aria-hidden="true"></span>' +
      '<div><strong>' + esc(status.text) + "</strong> <span>" + esc(status.sub) + "</span></div>" +
      '<span class="actions-row">' + action + "</span>" + progress + "</div>";
  }

  function writerAutoHtml(settings, state) {
    var localState = (hub.models && hub.models.writer) || {};
    var rows = (state.models && state.models.length) ? state.models : hubModelRows("llm");
    var pick = state.recommended || localState.recommended || "";
    var row = rows.filter(function (item) { return item.id === pick; })[0];
    if (!row) return "";
    var local = (settings.writer_provider || "local") === "local";
    if (settings.writer && local && state.ready && state.active === row.id && !state.loading) return "";
    var ram = Number(state.ram_gb || localState.ram_gb || 0);
    var running = Boolean(settings.writer && local && state.ready && state.active);
    var activeRow = rows.filter(function (item) { return item.id === state.active; })[0];
    var why = (ram ? "This computer has " + ram + " GB of memory. " : "") + (running ? "AI Writer is running " + (activeRow ? activeRow.name : "a smaller model") + ". " : "") + row.name + " needs " + row.ram_gb + " GB and is the strongest model that fits here.";
    var busy = writerBusyNow();
    var label = running ? "Switch to " + row.name : row.installed ? "Use the best model for this PC" : "Set up this PC";
    return '<section class="setup-card writer-auto" aria-label="Recommended AI Writer model"><div class="setup-main"><strong>' +
      (running ? "Stronger model for this computer: " : row.installed ? "Best model for this computer: " : "Best setup for this computer: ") + esc(row.name) + "</strong><span>" + esc(why) +
      " One click installs it if needed, turns on AI Writer and lets Murmur act in your apps.</span></div>" +
      '<div class="setup-act"><button type="button" class="btn btn-sm btn-primary" id="writer-auto-setup"' + (busy ? " disabled" : "") + ">" +
      icon("download", 12) + esc(label) + "</button></div></section>";
  }

  function writerModeRow(settings) {
    var mode = settings.agent_mode === "dry_run" || settings.agent_mode === "guide" || settings.agent_mode === "background" ? settings.agent_mode : "drive";
    var options = [["drive", "Drive: uses your mouse and keyboard"], ["background", "Background: works without moving your pointer"], ["guide", "Guide: points at controls, never clicks"], ["dry_run", "Dry run: plans only, nothing is done"]].map(function (pair) {
      return '<option value="' + pair[0] + '"' + (pair[0] === mode ? " selected" : "") + ">" + pair[1] + "</option>";
    }).join("");
    var note = mode === "drive" ? "Murmur moves your pointer and types like a person. Move the mouse to take over."
      : mode === "background" ? "Murmur presses controls and fills fields through Windows without moving your pointer. You can keep working in another app."
      : mode === "guide" ? "Murmur highlights the control and explains it. It never clicks, types, opens or runs anything."
      : "Murmur plans and answers but does nothing. Nothing is clicked, typed, opened or run.";
    return '<div class="row"><div class="row-text"><strong>How Murmur acts in your apps</strong><span>' + esc(note) + '</span></div><select class="input select" id="writer-agent-mode" aria-label="How Murmur acts in your apps">' + options + "</select></div>";
  }

  function writerFrontierRow(settings) {
    var on = Boolean(settings.skydive_mode);
    var provider = writerProvider(settings.writer_provider || "local");
    var label = provider && provider.label ? provider.label : "your cloud AI";
    var note = on
      ? "On. Murmur plans with " + label + " and sends your screen and voice there."
      : "Off. Murmur plans on this computer. Turning it on sends your screen and voice to " + label + ".";
    var action = on
      ? '<button type="button" class="btn btn-sm" id="writer-frontier-off">Turn off Frontier mode</button>'
      : '<button type="button" class="btn btn-sm" id="writer-frontier-on">Turn on Frontier mode</button>';
    return '<div class="row"><div class="row-text"><strong>Frontier mode</strong><span>' + esc(note) + "</span></div>" + action + "</div>";
  }

  function writerBindMode(page) {
    var paint = function () { if (hub.route === "writer") paintWriter(page); };
    var agentMode = page.querySelector("#writer-agent-mode");
    if (agentMode) agentMode.addEventListener("change", async function () {
      try {
        await saveSettings({ agent_mode: agentMode.value });
        paint();
      } catch (error) { reportError(error); }
    });
    var frontierOn = page.querySelector("#writer-frontier-on");
    if (frontierOn) frontierOn.addEventListener("click", async function () {
      if (frontierOn.dataset.armed !== "true") {
        var provider = writerProvider((hub.settings && hub.settings.writer_provider) || "local");
        var label = provider && provider.label ? provider.label : "your cloud AI";
        frontierOn.dataset.armed = "true";
        frontierOn.textContent = "Yes, send my screen and voice to " + label;
        return;
      }
      try {
        await saveSettings({ skydive_mode: true, frontier_consent: true });
        paint();
      } catch (error) { reportError(error); }
    });
    var frontierOff = page.querySelector("#writer-frontier-off");
    if (frontierOff) frontierOff.addEventListener("click", async function () {
      try {
        await saveSettings({ skydive_mode: false });
        paint();
      } catch (error) { reportError(error); }
    });
  }

  function writerMurmurHtml(settings) {
    return writerSubHtml("Speaking and drafting", "How Murmur turns your spoken requests into words.",
        '<div class="row"><div class="row-text"><strong>Your instructions</strong><span>Tell Murmur how you like to work, for example which app you prefer. It reads this on every request.</span></div><input class="input" id="writer-instructions" type="text" maxlength="2000" aria-label="Your instructions" value="' + esc(settings.writer_instructions || "") + '" /></div>' +
        '<div class="row"><div class="row-text"><strong>Instructions for one app</strong><span>Extra rules only in that app, for example Notepad with short lines. Type the app name as Windows shows it, such as notepad.exe.</span></div><input class="input" id="writer-app-note-process" type="text" maxlength="120" placeholder="notepad.exe" aria-label="App name for these instructions" /><input class="input" id="writer-app-note" type="text" maxlength="2000" placeholder="Short lines, in Portuguese." aria-label="Instructions for this app" /><button type="button" class="btn btn-sm" id="writer-app-note-save">Save</button></div>' +
        switchRow("Turn AI Writer & Murmur on", "writer", Boolean(settings.writer), "Use the Murmur shortcut for AI Writer writing and Murmur tasks.") +
        switchRow("Show me the draft before it lands", "writer_review", Boolean(settings.writer_review), "You read the draft in the card and press Confirm to insert it.")) +
      writerSubHtml("Acting in your apps", "Murmur asks before anything you did not name.",
        switchRow("Let Murmur click and type in your apps", "writer_actions", Boolean(settings.writer_actions), "It reads the window, clicks, types, opens files and runs commands. It asks before anything you did not name.") +
        switchRow("Refuse voice orders during a call", "call_mute", settings.call_mute !== false, "While a call app is in front, voice orders are refused so another voice cannot drive Murmur. Stop and pause always work.") +
        switchRow("Focus the app while I speak", "early_focus", Boolean(settings.early_focus), "On: saying an app name brings that window forward before the sentence ends. Off: speech only prepares, nothing moves until the sentence ends.") +
        writerModeRow(settings));
  }

  function writerScreenHtml(settings) {
    var stay = Number(settings.annotation_seconds || 8);
    var annotationOptions = [4, 8, 15, 30].map(function (seconds) {
      return '<option value="' + seconds + '"' + (seconds === stay ? " selected" : "") + ">" + seconds + " seconds</option>";
    }).join("");
    var cursorSpeed = settings.cursor_speed === "fast" ? "fast" : settings.cursor_speed === "deliberate" ? "deliberate" : "normal";
    var speedOptions = [["deliberate", "Deliberate"], ["normal", "Normal"], ["fast", "Fast"]].map(function (item) {
      return '<option value="' + item[0] + '"' + (item[0] === cursorSpeed ? " selected" : "") + ">" + item[1] + "</option>";
    }).join("");
    var tolerance = settings.pointer_tolerance === "assistive" ? "assistive" : "normal";
    var toleranceOptions = [["normal", "Normal"], ["assistive", "Assistive"]].map(function (item) {
      return '<option value="' + item[0] + '"' + (item[0] === tolerance ? " selected" : "") + ">" + item[1] + "</option>";
    }).join("");
    return writerSubHtml("Screen memory", "What Murmur keeps in memory while it works.",
        switchRow("Keep a short screen memory", "screen_memory", Boolean(settings.screen_memory && settings.screen_memory_consent), "Keeps the last 30 frames of the display in front in memory only, so Murmur sees the screen while it works and can answer questions about what just happened. Turn it off to capture the screen only when you ask a screen question. Off until you allow it.") +
        '<div class="row"><div class="row-text"><strong>Never capture these apps</strong><span>App names separated by commas, such as notepad, chrome. Murmur never captures or reads these windows, like password manager windows.</span></div><input class="input" id="writer-excluded-apps" type="text" maxlength="500" value="' + esc((settings.excluded_apps || []).join(", ")) + '" aria-label="Apps Murmur never captures" /><button type="button" class="btn btn-sm" id="writer-excluded-save">Save</button></div>' +
        '<div class="actions-row"><button type="button" class="btn btn-sm" id="writer-screen-clear">' + icon("trash", 12) + ' Clear screen memory</button></div>' +
        '<p class="note">Murmur can see the screen: it captures the display where the front window is, including other windows on that display. Screen capture pauses while a password manager window, an excluded app window or a Windows security prompt is visible on the captured screen. Frames stay in memory on this PC and are never saved. In local mode screen data never leaves this PC. A cloud screen question sends the image to the provider you chose.</p>') +
      writerSubHtml("Pointer and click feedback", "How Murmur shows where it is looking or clicking.",
        '<div class="row"><div class="row-text"><strong>Pointer highlight</strong><span>How long an on-screen highlight stays.</span></div><select class="input select" id="writer-pointers" aria-label="Pointer highlight">' + annotationOptions + "</select></div>" +
        '<div class="row"><div class="row-text"><strong>Cursor speed</strong><span>Deliberate glides slowly so each move is easy to follow. Normal glides to each click. Fast moves without the visible glide.</span></div><select class="input select" id="writer-cursor-speed" aria-label="Cursor speed">' + speedOptions + "</select></div>" +
        '<div class="row"><div class="row-text"><strong>Pointer tolerance</strong><span>Normal pauses a running task when you move the mouse. Assistive ignores pointer drift for head trackers and gamepads; a click or a key still pauses the task.</span></div><select class="input select" id="writer-pointer-tolerance" aria-label="Pointer tolerance">' + toleranceOptions + "</select></div>") +
      writerSubHtml("Cloud planning", "Optional mode that sends your screen and voice to a cloud AI.", writerFrontierRow(settings));
  }

  function writerExtrasHtml(settings) {
    return writerSubHtml("Sound", "How the app sounds. Murmur never speaks replies aloud.",
        switchRow("Interface sounds", "ui_sounds", Boolean(settings.ui_sounds), "Soft short tones when listening starts, when an action finishes and on pause. Made on this PC, off by default.")) +
      writerSubHtml("Notes and tips", "Small helpers between requests.",
        switchRow("Remember notes", "manage_memory", Boolean(settings.manage_memory), "Keep notes between requests.") +
        switchRow("Show tips", "show_tips", settings.show_tips !== false, "A short help note on screen when a window shows an error or opens again. It never shows while you type."));
  }
