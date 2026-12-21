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

  function writerLocalRowsHtml(rows, activeId, busy, external) {
    if (!rows.length) return '<p class="empty">No Murmur models are listed.</p>';
    return rows.map(function (row) {
      var active = !external && row.id === activeId;
      var progress = Math.round(Number(row.progress || 0) * 100);
      var meta = row.installed ? bytesLabel(row.bytes) + " on disk" : bytesLabel(row.size) + " download";
      var detail = (row.note ? row.note + " · " : "") + meta + (row.licence ? " · " + row.licence : "");
      var search = [row.id, row.name, row.note || "", row.licence || "", row.vision ? "vision screenshots" : ""].join(" ").toLowerCase();
      var side;
      if (row.download) {
        side = '<span class="model-state">' + (progress || 0) + '%</span><span class="progress" aria-label="Downloading"><span class="progress-bar" style="width:' + (progress || 8) + '%"></span></span>' +
          '<button type="button" class="btn btn-sm btn-ghost" data-writer-cancel>Cancel</button>';
      } else if (row.installed && active) {
        side = '<span class="model-state"><span class="dot is-ok" aria-hidden="true"></span>Active</span>';
      } else if (row.installed) {
        side = '<span class="model-state">Installed</span><button type="button" class="btn btn-sm" data-writer-use="' + esc(row.id) + '">Use</button>';
      } else {
        side = '<button type="button" class="btn btn-sm" data-writer-install="' + esc(row.id) + '"' + (busy ? " disabled" : "") + ">" + icon("download", 12) + " Install</button>";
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
    var list = rows.length ? '<div class="rows">' + rows.slice(0, 12).map(function (row) {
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
    var installed = rows.filter(function (row) { return row.installed; })[0] || null;
    var recommended = rows.filter(function (row) { return row.recommended; })[0] || null;
    if (downloading) {
      var percent = Math.round(Number(downloading.progress || 0) * 100);
      return '<div class="row"><div class="row-text"><strong>Getting ' + esc(downloading.name) + ' ready</strong><span>Downloading ' + percent + '%. It finishes on its own and stays on this computer.</span></div>' +
        '<span class="progress progress-wide" aria-label="Downloading"><span class="progress-bar" style="width:' + (percent || 8) + '%"></span></span></div>';
    }
    if (installed) {
      var status = vision.ready ? "Running on this computer for images and video." : "Installed. It loads only when Murmur looks at an image or video, and unloads after two idle minutes.";
      var tier = installed.tag ? installed.tag + (installed.ram_gb ? " · " + installed.ram_gb + " GB RAM · " : " · ") : "";
      return '<div class="row"><div class="row-text"><strong>' + esc(installed.name) + ' is ready</strong><span>' + esc(status + " " + tier + installed.note) + '</span></div><span class="dot is-ok" aria-hidden="true"></span></div>';
    }
    if (!recommended) {
      return '<div class="row"><div class="row-text"><strong>Text and controls only</strong><span>This computer does not have enough memory for a screen vision model. Murmur reads text with Windows OCR and the accessibility tree.</span></div></div>';
    }
    var recommendedTier = recommended.tag ? recommended.tag + (recommended.ram_gb ? " · " + recommended.ram_gb + " GB RAM · " : " · ") : "";
    return '<div class="row"><div class="row-text"><strong>See pictures, colours and video</strong><span>' + esc(recommended.name + " · " + recommendedTier + writerVisionSize(recommended.size) + " download. Stays on this computer and loads only when needed. " + recommended.note) + '</span></div>' +
      '<div class="row-end"><button type="button" class="btn btn-sm btn-primary" data-vision-install="' + esc(recommended.id) + '">' + icon("download", 12) + " See the screen in more detail — install</button></div></div>";
  }
