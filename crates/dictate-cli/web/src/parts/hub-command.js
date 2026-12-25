  var commandIndex = 0;
  var commandRows = [];

  function commandItems() {
    var settings = hub.settings || {};
    var onOff = function (value) { return value ? "On" : "Off"; };
    var items = [
      { group: "Pages", label: "Home", hint: "Page", icon: "home", run: function () { location.hash = "#/home"; } },
      { group: "Pages", label: "Dictation", hint: "Page", icon: "mic", run: function () { location.hash = "#/dictate"; } },
      { group: "Pages", label: "Cleanup", hint: "Page", icon: "waves", run: function () { location.hash = "#/post"; } },
      { group: "Pages", label: "AI Writer", hint: "Page", icon: "pen", run: function () { location.hash = "#/writer"; } },
      { group: "Pages", label: "Murmur", hint: "Page", icon: "blob", run: function () { location.hash = "#/companion"; } },
      { group: "Pages", label: "History", hint: "Page", icon: "clock", run: function () { location.hash = "#/history"; } },
      { group: "Pages", label: "Notes", hint: "Page", icon: "chat", run: function () { location.hash = "#/notes"; } },
      { group: "Pages", label: "Shortcuts", hint: "Page", icon: "keyboard", run: function () { location.hash = "#/shortcuts"; } },
      { group: "Pages", label: "Settings", hint: "Page", icon: "sliders", run: function () { location.hash = "#/settings"; } },
      { group: "Settings", label: "Silent actions", hint: onOff(settings.silent_actions), icon: "sliders", run: function () { location.hash = "#/writer"; } },
      { group: "Settings", label: "Screen memory", hint: onOff(settings.screen_memory), icon: "sliders", run: function () { location.hash = "#/writer"; } },
      { group: "Settings", label: "Cursor speed", hint: String(settings.cursor_speed || "normal"), icon: "sliders", run: function () { location.hash = "#/writer"; } },
      { group: "Settings", label: "Interface sounds", hint: onOff(settings.ui_sounds), icon: "sliders", run: function () { location.hash = "#/writer"; } },
      { group: "Actions", label: "Start dictation", hint: "Island", icon: "mic", keys: function () { return (hub.settings || {}).shortcut || ""; }, run: function () { hubInvoke("show_island", { listen: true }).catch(reportError); } },
      { group: "Actions", label: "Open island options", hint: "Island", icon: "sliders", run: function () { hubInvoke("show_island").catch(reportError); } },
      { group: "Actions", label: "Keyboard shortcuts", hint: "Help", icon: "keyboard", run: function () { openShortcutSheet(); } },
      { group: "Actions", label: "Check for updates", hint: "System", icon: "refresh", run: function () { if (location.hash !== "#/settings") location.hash = "#/settings"; setTimeout(function () { hubCheckUpdate(true); }, 400); } },
      { group: "Actions", label: "Health check", hint: "Engine", icon: "refresh", run: function () { api("/health").then(function (health) { reportError(new Error("Health check is fine. Dictation " + (health.dictation_ready ? "ready" : "not ready") + ", writer " + (health.writer_ready ? "ready" : "not ready") + ", " + health.models_installed + " models installed.")); }).catch(reportError); } },
      { group: "Actions", label: "Undo last file", hint: "Undo", icon: "refresh", run: function () { api("/activity/undo", { method: "POST" }).then(function (reply) { reportError(new Error((reply && reply.text) || "Last file change undone.")); }).catch(reportError); } },
      { group: "Actions", label: "Undo last task", hint: "Undo", icon: "refresh", run: function () { api("/reflex", { method: "POST", body: JSON.stringify({ text: "undo last task" }) }).then(function (reply) { reportError(new Error((reply && reply.text) || "Last task undone.")); }).catch(reportError); } },
      { group: "Actions", label: "Clear overlay", hint: "Overlay", icon: "close", run: function () { hubInvoke("overlay_clear").catch(reportError); } },
      { group: "Actions", label: "Clear screen memory", hint: "Screen", icon: "trash", run: function () { api("/eyes/clear", { method: "POST" }).then(function () { reportError(new Error("Screen memory cleared.")); }).catch(reportError); } }
    ];
    hubModelRows("llm").concat(hubModelRows("stt")).forEach(function (row) {
      items.push({ group: "Models", label: row.name || row.id, hint: row.installed ? "Installed" : "Install", icon: "download", run: function () { location.hash = "#/writer"; } });
    });
    hubAllProviders().forEach(function (row) {
      items.push({ group: "Providers", label: row.label || row.name, hint: "AI provider", icon: "pen", run: function () { location.hash = "#/writer"; } });
    });
    Object.keys(settings.snippets || {}).forEach(function (cue) {
      items.push({ group: "Snippets", label: cue, hint: "Copies the text", icon: "chat", run: function () { copyText(settings.snippets[cue]); } });
    });
    (hub.history || []).slice(0, 8).forEach(function (entry) {
      var text = String(entry.text || entry.raw || "").trim();
      if (text) items.push({ group: "Recent", label: text.length > 48 ? text.slice(0, 48) + "…" : text, hint: "Dictation", icon: "clock", run: function () { location.hash = "#/history"; } });
    });
    return items;
  }

  function palettePaint() {
    var input = document.getElementById("palette-input");
    var list = document.getElementById("palette-list");
    if (!input || !list) return;
    var query = input.value.trim().toLowerCase();
    commandRows = commandItems().filter(function (item) {
      return !query || (item.label + " " + item.group + " " + item.hint).toLowerCase().indexOf(query) !== -1;
    });
    if (!commandRows.length) {
      list.innerHTML = '<p class="palette-empty">No command matches "' + esc(query) + '".</p>';
      return;
    }
    if (commandIndex >= commandRows.length) commandIndex = 0;
    var html = "";
    var group = "";
    commandRows.forEach(function (item, index) {
      if (item.group !== group) {
        group = item.group;
        html += '<div class="palette-group">' + esc(group) + "</div>";
      }
      html +=
        '<button type="button" class="palette-item" role="option" data-command="' + index + '" aria-selected="' + (index === commandIndex ? "true" : "false") + '">' +
        icon(item.icon, 15) + "<strong>" + esc(item.label) + "</strong><em>" + esc(item.hint) + "</em></button>";
    });
    list.innerHTML = html;
  }

  function paletteSelect(next) {
    if (!commandRows.length) return;
    commandIndex = (next + commandRows.length) % commandRows.length;
    palettePaint();
    var active = document.querySelector('#palette-list [aria-selected="true"]');
    if (active && active.scrollIntoView) active.scrollIntoView({ block: "nearest" });
  }

  function paletteRun(index) {
    var item = commandRows[index];
    if (!item) return;
    closePalette();
    item.run();
  }

  function openPalette() {
    var node = document.getElementById("palette");
    if (!node) return;
    closeShortcutSheet();
    commandIndex = 0;
    node.hidden = false;
    var input = document.getElementById("palette-input");
    if (input) { input.value = ""; input.focus(); }
    palettePaint();
    Promise.all([
      hubLoadSettings(true).catch(function () { return null; }),
      hubLoadModels(true).catch(function () { return null; }),
      api("/history?limit=8").then(function (items) { hub.history = items || []; }).catch(function () { return null; })
    ]).then(function () { if (paletteOpen()) palettePaint(); });
  }

  function closePalette() {
    var node = document.getElementById("palette");
    if (node) node.hidden = true;
    var input = document.getElementById("palette-input");
    if (input) input.blur();
  }

  function paletteOpen() {
    var node = document.getElementById("palette");
    return Boolean(node && !node.hidden);
  }

  async function paintShortcutSheet() {
    var body = document.getElementById("shortcuts-body");
    if (!body) return;
    try { await hubLoadSettings(true); } catch (error) { void error; }
    var settings = hub.settings || {};
    var global = [
      ["Start or hold to dictate", settings.shortcut],
      ["Hands-free dictation", settings.hands_free],
      ["Murmur", settings.command],
      ["Undo last dictation", settings.undo],
      ["Copy last dictation", settings.copy_shortcut],
      ["Emergency stop", settings.panic_stop_shortcut]
    ];
    var local = [
      ["Commands", "Ctrl+K"],
      ["This list", "?"],
      ["Close a popup", "Esc"],
      ["Move through results", "↑ / ↓"],
      ["Run the selected item", "Enter"]
    ];
    function rows(list) {
      return list.map(function (pair) { return '<div class="sheet-row"><span>' + esc(pair[0]) + '</span><span class="keys">' + keysHtml(pair[1]) + "</span></div>"; }).join("");
    }
    body.innerHTML =
      '<section class="sheet-section"><h3>Global · work in any app</h3>' + rows(global) + "</section>" +
      '<section class="sheet-section"><h3>In Murmur</h3>' + rows(local) + "</section>";
  }

  function openShortcutSheet() {
    var node = document.getElementById("shortcuts");
    if (!node) return;
    closePalette();
    node.hidden = false;
    paintShortcutSheet();
    var close = node.querySelector(".modal-close");
    if (close) close.focus();
  }

  function closeShortcutSheet() {
    var node = document.getElementById("shortcuts");
    if (node) node.hidden = true;
  }

  function bootCommands() {
    var host = document.createElement("div");
    host.innerHTML =
      '<div class="palette" id="palette" hidden>' +
      '<div class="palette-backdrop" data-palette-close></div>' +
      '<div class="palette-dialog" role="dialog" aria-modal="true" aria-label="Commands">' +
      '<div class="palette-search">' + icon("search", 15) +
      '<input class="palette-input" id="palette-input" type="text" placeholder="Type a page or a command…" autocomplete="off" spellcheck="false" role="combobox" aria-expanded="true" aria-controls="palette-list" aria-label="Search commands" /></div>' +
      '<div class="palette-list" id="palette-list" role="listbox" aria-label="Commands"></div>' +
      '<div class="palette-foot"><span><kbd>↑</kbd><kbd>↓</kbd> move</span><span><kbd>Enter</kbd> run</span><span><kbd>Esc</kbd> close</span></div>' +
      "</div></div>" +
      '<div class="modal" id="shortcuts" hidden>' +
      '<div class="modal-backdrop" data-shortcuts-close></div>' +
      '<div class="modal-dialog" role="dialog" aria-modal="true" aria-labelledby="shortcuts-title">' +
      '<div class="modal-head"><div><h2 id="shortcuts-title">Keyboard shortcuts</h2><p>Global shortcuts work in any app while Murmur runs. Change them on the Shortcuts page.</p></div>' +
      '<button type="button" class="modal-close" data-shortcuts-close aria-label="Close shortcuts">' + icon("close", 14) + "</button></div>" +
      '<div class="modal-body"><div class="sheet-sections" id="shortcuts-body"></div></div>' +
      '<div class="modal-foot"><span>Shortcut settings</span><a class="link" href="#/shortcuts" data-shortcuts-close>Open Shortcuts →</a></div>' +
      "</div></div>";
    while (host.firstChild) document.body.appendChild(host.firstChild);

    var input = document.getElementById("palette-input");
    var list = document.getElementById("palette-list");
    if (input) {
      input.addEventListener("input", function () { commandIndex = 0; palettePaint(); });
      input.addEventListener("keydown", function (event) {
        if (event.key === "ArrowDown") { event.preventDefault(); paletteSelect(commandIndex + 1); }
        else if (event.key === "ArrowUp") { event.preventDefault(); paletteSelect(commandIndex - 1); }
        else if (event.key === "Enter") { event.preventDefault(); paletteRun(commandIndex); }
      });
    }
    if (list) {
      list.addEventListener("click", function (event) {
        var item = event.target.closest("[data-command]");
        if (item) paletteRun(Number(item.dataset.command));
      });
      list.addEventListener("mousemove", function (event) {
        var item = event.target.closest("[data-command]");
        if (!item) return;
        var index = Number(item.dataset.command);
        if (index === commandIndex) return;
        commandIndex = index;
        list.querySelectorAll("[data-command]").forEach(function (row) { row.setAttribute("aria-selected", row === item ? "true" : "false"); });
      });
    }

    document.addEventListener("click", function (event) {
      if (event.target.closest("[data-palette-close]") || event.target.closest("#open-commands")) {
        if (event.target.closest("#open-commands")) openPalette(); else closePalette();
        return;
      }
      if (event.target.closest("[data-shortcuts-close]")) { closeShortcutSheet(); return; }
      if (event.target.closest("[data-open-shortcuts]")) openShortcutSheet();
    });

    document.addEventListener("keydown", function (event) {
      var key = String(event.key || "").toLowerCase();
      if ((event.ctrlKey || event.metaKey) && key === "k") {
        event.preventDefault();
        if (paletteOpen()) closePalette(); else openPalette();
        return;
      }
      if (event.key === "Escape") {
        if (paletteOpen()) { event.stopPropagation(); closePalette(); return; }
        var sheet = document.getElementById("shortcuts");
        if (sheet && !sheet.hidden) { event.stopPropagation(); closeShortcutSheet(); return; }
      }
      if (event.key === "?" && !event.ctrlKey && !event.metaKey && !event.altKey) {
        var target = event.target;
        var tag = target && target.tagName ? target.tagName.toLowerCase() : "";
        if (tag === "input" || tag === "textarea" || tag === "select" || (target && target.isContentEditable)) return;
        var open = document.getElementById("shortcuts");
        if (open && open.hidden) { event.preventDefault(); openShortcutSheet(); }
      }
    });
  }
