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

  function writerVisionHtml(vision) {
    if (!vision) return '<p class="empty">Screen vision is not available right now.</p>';
    var rows = vision.profiles || [];
    var downloading = rows.filter(function (row) { return row.download; })[0] || null;
    var installedRow = rows.filter(function (row) { return row.installed; })[0] || null;
    var recommended = rows.filter(function (row) { return row.recommended; })[0] || null;
    var error = vision.error ? '<p class="note note-bad">' + esc(vision.error) + "</p>" : "";
    if (downloading) {
      var percent = writerPercent(downloading);
      var downloadingTier = downloading.tag ? downloading.tag + (downloading.ram_gb ? " · " + downloading.ram_gb + " GB RAM · " : " · ") : "";
      return '<div class="vision-card" aria-label="Screen vision download">' +
        '<div class="vision-card-head"><span class="dot is-off" aria-hidden="true"></span><div class="row-text"><strong>Getting screen vision ready</strong><span>' + esc(downloading.name + " · " + downloadingTier + writerVisionSize(downloading.size) + " download") + "</span></div></div>" +
        '<div class="vision-progress"><span class="model-state">Installing · ' + percent + "%</span>" + writerBar(percent, "Downloading screen vision") + '<span class="row-val">' + esc(writerTransfer(downloading)) + "</span>" +
        '<button type="button" class="btn btn-sm btn-ghost" data-writer-cancel>Cancel</button></div>' +
        '<p class="note">It finishes on its own, stays on this computer and loads only when Murmur looks at a screen.</p></div>';
    }
    if (installedRow) {
      var installedTier = installedRow.tag ? installedRow.tag + (installedRow.ram_gb ? " · " + installedRow.ram_gb + " GB RAM · " : " · ") : "";
      var stateLine = vision.loading ? "Loading the screen vision model…" : vision.ready ? "Running now for images, pages and video." : "Installed. It loads only when Murmur looks at an image or video, and unloads after two idle minutes.";
      return '<div class="vision-card is-ready" aria-label="Screen vision status">' +
        '<div class="vision-card-head"><span class="dot is-ok" aria-hidden="true"></span><div class="row-text"><strong>' + esc(installedRow.name) + (vision.recommended === installedRow.id ? " " + hubPickBadge() : "") + " is ready</strong><span>" + esc(installedTier + stateLine + " " + installedRow.note) + "</span></div></div>" +
        error + '<p class="note">Screen vision is on by default for every AI you choose. Ask Murmur about a screen, an image or a video whenever you need it.</p></div>';
    }
    if (!recommended) {
      return '<div class="vision-card"><div class="vision-card-head"><span class="dot is-off" aria-hidden="true"></span><div class="row-text"><strong>Text and controls only</strong><span>This computer does not have enough memory for a screen vision model. Murmur reads text with Windows OCR and the accessibility tree.</span></div></div></div>';
    }
    var recommendedTier = recommended.tag ? recommended.tag + (recommended.ram_gb ? " · " + recommended.ram_gb + " GB RAM · " : " · ") : "";
    return '<div class="vision-card is-waiting" aria-label="Screen vision setup">' +
      '<div class="vision-card-head"><span class="dot is-off" aria-hidden="true"></span><div class="row-text"><strong>See pictures, colours and video</strong><span>' + hubPickBadge() + " " + esc(recommended.name + " · " + recommendedTier + writerVisionSize(recommended.size) + " download. " + recommended.note) + "</span></div></div>" +
      '<p class="note">Murmur uses your AI\'s own vision when it has one. This local model adds vision for local models and acts as a backup for the rest. It installs on its own after AI Writer is set up, or start it now.</p>' +
      error + '<div class="actions-row"><button type="button" class="btn btn-sm btn-primary" data-vision-install="' + esc(recommended.id) + '">' + icon("download", 12) + " Install screen vision now</button></div></div>";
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

  function writerMurmurHtml(settings) {
    return '<div class="row"><div class="row-text"><strong>Your instructions</strong><span>Tell Murmur how you like to work, for example which app you prefer. It reads this on every request.</span></div><input class="input" id="writer-instructions" type="text" maxlength="2000" aria-label="Your instructions" value="' + esc(settings.writer_instructions || "") + '" /></div>' +
      switchRow("Turn AI Writer & Murmur on", "writer", Boolean(settings.writer), "Use the Murmur shortcut for AI Writer writing and Murmur tasks.") +
      switchRow("Show me the draft before it lands", "writer_review", Boolean(settings.writer_review), "You read the draft in the card and press Confirm to insert it.") +
      switchRow("Let Murmur click and type in your apps", "writer_actions", Boolean(settings.writer_actions), "It reads the window, clicks, types, opens files and runs commands. It asks before anything you did not name.") +
      switchRow("Guide mode (point only)", "guide_mode", Boolean(settings.guide_mode), "Murmur points at the control with a highlight but never clicks, types, opens or runs anything. Turn it off to let Murmur act.") +
      switchRow("Silent background actions", "silent_actions", Boolean(settings.silent_actions), "Presses controls and fills empty fields through Windows UI Automation without moving the pointer or taking focus.");
  }

  function writerScreenHtml(settings) {
    var devices = (hub.writer && hub.writer.devices) || [];
    var deviceOptions = '<option value="">Auto</option>' + devices.map(function (name) {
      return '<option value="' + esc(name) + '"' + (name === settings.writer_device ? " selected" : "") + ">" + esc(name) + "</option>";
    }).join("");
    var stay = Number(settings.annotation_seconds || 8);
    var annotationOptions = [4, 8, 15, 30].map(function (seconds) {
      return '<option value="' + seconds + '"' + (seconds === stay ? " selected" : "") + ">" + seconds + " seconds</option>";
    }).join("");
    var cursorSpeed = settings.cursor_speed === "fast" ? "fast" : settings.cursor_speed === "deliberate" ? "deliberate" : "normal";
    var speedOptions = [["deliberate", "Deliberate"], ["normal", "Normal"], ["fast", "Fast"]].map(function (item) {
      return '<option value="' + item[0] + '"' + (item[0] === cursorSpeed ? " selected" : "") + ">" + item[1] + "</option>";
    }).join("");
    return switchRow("Keep a short screen memory", "screen_memory", Boolean(settings.screen_memory), "Keeps the last 30 frames of the front window in memory only, so Murmur sees the screen while it works and can answer questions about what just happened. Turn it off to capture the screen only when you ask a screen question. On by default.") +
      '<div class="row"><div class="row-text"><strong>Graphics card</strong><span>Which card runs local models. Used the next time a model starts.</span></div><select class="input select" id="writer-device" aria-label="Graphics card">' + deviceOptions + "</select></div>" +
      '<div class="row"><div class="row-text"><strong>Pointer highlight</strong><span>How long an on-screen highlight stays.</span></div><select class="input select" id="writer-pointers" aria-label="Pointer highlight">' + annotationOptions + "</select></div>" +
      '<div class="row"><div class="row-text"><strong>Cursor speed</strong><span>Deliberate glides slowly so each move is easy to follow. Normal glides to each click. Fast moves without the visible glide.</span></div><select class="input select" id="writer-cursor-speed" aria-label="Cursor speed">' + speedOptions + "</select></div>" +
      switchRow("Frontier mode", "skydive_mode", Boolean(settings.skydive_mode), "Plans with your cloud AI instead of a local model, like OpenAI Skydive. Your screen and voice go to that provider. Needs a cloud AI picked above. Local mode is the default.");
  }

  function writerExtrasHtml(settings) {
    return switchRow("Remember notes", "manage_memory", Boolean(settings.manage_memory), "Keep notes between requests.") +
      switchRow("Show tips", "show_tips", settings.show_tips !== false, "A short help note on screen when a window shows an error or opens again. It never shows while you type.") +
      switchRow("Voice replies (TTS)", "voice_replies", Boolean(settings.voice_replies), "Speaks short Murmur replies aloud on this PC. It stops at once when you start talking.");
  }
