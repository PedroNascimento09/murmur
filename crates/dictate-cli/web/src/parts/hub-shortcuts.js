  var SHORTCUT_EDITABLE = [
    ["Dictate", [["shortcut", "Dictate", "Start or hold to dictate in any app. This is the Dictate island only."], ["hands_free", "Hands-free", "Keep listening without holding the keys."], ["undo", "Undo last dictation", "Remove the text Dictate just typed."], ["copy_shortcut", "Copy last dictation", "Copy the most recent dictation again."]]],
    ["Murmur", [["command", "Open Murmur", "Start Murmur listening in any app. AI Writer requests land at your cursor; Murmur actions click, type and draw on screen after asking first. Double-click the dot or press Esc twice to close."], ["panic_stop_shortcut", "Emergency stop", "Stop dictation, speech, the AI Writer and open actions at once. Leave it empty to turn it off."]]],
    ["Navigation", [
      ["", "Move through results", "↑ / ↓", "Change selection in lists and the command palette."],
      ["", "Run the selected item", "Enter", "Run the highlighted command or confirm a dialog."],
      ["", "Close a popup", "Esc", "Close the palette, a menu or a dialog."]
    ]],
    ["System", [
      ["", "Open commands", "Ctrl+K", "Search pages and actions from anywhere in the window."],
      ["", "Keyboard shortcuts", "?", "Open the shortcut list."]
    ]]
  ];
  var SHORTCUT_DEFAULTS = { shortcut: "Ctrl+Alt+D", hands_free: "Ctrl+Alt+Shift+D", command: "Ctrl+Alt+M", undo: "Ctrl+Alt+Z", copy_shortcut: "", panic_stop_shortcut: "Ctrl+Alt+Backspace" };
  var shortcutCapture = "";
  var shortcutsKeyboardBound = false;

  async function bootShortcuts() {
    var page = document.getElementById("page");
    shortcutCapture = "";
    await hubLoadSettings(true);
    paintShortcuts(page);
  }

  function shortcutLabel(key) {
    var found = null;
    SHORTCUT_EDITABLE.forEach(function (group) {
      group[1].forEach(function (row) {
        if (row[0] === key) found = row[1];
      });
    });
    return found || key;
  }

  function normalizeShortcut(value) {
    return String(value || "").trim().toLowerCase();
  }

  function shortcutConflicts(settings) {
    var used = {};
    SHORTCUT_EDITABLE.forEach(function (group) {
      group[1].forEach(function (row) {
        if (!row[0]) return;
        var value = normalizeShortcut(settings[row[0]]);
        if (!value) return;
        if (!used[value]) used[value] = [];
        used[value].push(row[1]);
      });
    });
    return used;
  }

  function editableRow(key, label, hint, settings, conflicts) {
    var value = String(settings[key] || "").trim();
    var fallback = SHORTCUT_DEFAULTS[key] || "";
    var rivals = value ? conflicts[normalizeShortcut(value)].filter(function (name) { return name !== label; }) : [];
    var conflict = rivals.length ? '<span class="conflict">Also used by ' + esc(rivals.join(", ")) + "</span>" : "";
    var shown = shortcutCapture === key ? '<span class="row-val">Press keys…</span>' : value ? keysHtml(value) : '<span class="row-val">Set shortcut</span>';
    var altgr = /^ctrl\+alt\+[a-z0-9]$/.test(normalizeShortcut(value)) ? '<small class="conflict shortcut-altgr">Ctrl+Alt plus a letter or number is AltGr on keyboards such as Portuguese, so it may type a symbol. If that happens, pick another shortcut, for example Ctrl+Shift+Space.</small>' : "";
    return (
      '<div class="shortcut-row" data-shortcut-row="' + esc(key) + '"><span class="shortcut-text"><strong>' + esc(label) + "</strong><small>" + esc(hint) + "</small>" + altgr + "</span>" +
      '<span class="shortcut-end">' + conflict +
      '<button type="button" class="keycap-btn" data-shortcut-capture="' + esc(key) + '" data-capturing="' + (shortcutCapture === key ? "1" : "0") + '" aria-label="Change shortcut for ' + esc(label) + '" title="Click, then press the keys">' +
      shown + "</button>" +
      '<input type="hidden" data-shortcut="' + esc(key) + '" value="' + esc(value) + '" />' +
      '<button type="button" class="btn btn-sm btn-ghost" data-shortcut-reset="' + esc(key) + '" aria-label="Reset shortcut for ' + esc(label) + ' to default" title="Reset to default' + (fallback ? " " + esc(fallback) : "") + '"' + (value && value !== fallback ? "" : " disabled") + ">Reset</button>" +
      "</span></div>"
    );
  }

  function fixedRow(label, keys, hint) {
    return (
      '<div class="shortcut-row"><span class="shortcut-text"><strong>' + esc(label) + "</strong>" + (hint ? "<small>" + esc(hint) + "</small>" : "") + "</span>" +
      '<span class="shortcut-end"><span class="keys">' + keysHtml(keys) + "</span></span></div>"
    );
  }

  function paintShortcuts(page) {
    var settings = hub.settings || {};
    var conflicts = shortcutConflicts(settings);
    page.innerHTML =
      pageHead("Shortcuts", "Click a shortcut, press the keys, and it saves. Global shortcuts work in any app while Murmur runs. Dictation is separate from AI Writer and Murmur.") +
      SHORTCUT_EDITABLE.map(function (group) {
        var rows = group[1].map(function (row) {
          if (!row[0]) return fixedRow(row[1], row[2], row[3]);
          return editableRow(row[0], row[1], row[2], settings, conflicts);
        }).join("");
        return section(group[0], null, rows);
      }).join("");
    bindShortcuts(page);
  }

  function bindShortcuts(page) {
    var settings = hub.settings || {};
    page.oncontextmenu = function (event) {
      var row = event.target.closest("[data-shortcut-row]");
      if (!row) return;
      var key = row.dataset.shortcutRow;
      var fallback = SHORTCUT_DEFAULTS[key] || "";
      openContextMenu(event, [
        { label: "Change shortcut", hint: "click", run: function () { startShortcutCapture(page, key); } },
        { label: "Reset to default", danger: true, disabled: !settings[key] || settings[key] === fallback, run: function () { saveShortcut(page, key, fallback); } }
      ]);
    };
    page.querySelectorAll("[data-shortcut-capture]").forEach(function (button) {
      button.addEventListener("click", function () { startShortcutCapture(page, button.dataset.shortcutCapture); });
    });
    bindChoice(page, "[data-shortcut-reset]", function (button) {
      return saveShortcut(page, button.dataset.shortcutReset, SHORTCUT_DEFAULTS[button.dataset.shortcutReset] || "");
    });
    if (shortcutsKeyboardBound) return;
    shortcutsKeyboardBound = true;
    document.addEventListener("keydown", function (event) {
      if (!shortcutCapture) return;
      if (hub.route !== "shortcuts") { shortcutCapture = ""; return; }
      var key = shortcutCapture;
      if (event.key === "Escape") {
        event.preventDefault();
        shortcutCapture = "";
        paintShortcuts(document.getElementById("page"));
        return;
      }
      if (["Control", "Alt", "Shift", "Meta"].indexOf(event.key) !== -1) return;
      event.preventDefault();
      event.stopPropagation();
      var parts = [];
      if (event.ctrlKey) parts.push("Ctrl");
      if (event.altKey) parts.push("Alt");
      if (event.shiftKey) parts.push("Shift");
      if (event.metaKey) parts.push("Win");
      var name = event.key === " " ? "Space" : event.key.length === 1 ? event.key.toUpperCase() : event.key;
      if (parts.length === 0 && !/^F\d{1,2}$/.test(name)) {
        reportError(new Error("Add Ctrl, Alt or Shift to the shortcut."));
        return;
      }
      parts.push(name);
      shortcutCapture = "";
      var page = document.getElementById("page");
      saveShortcut(page, key, parts.join("+"));
    }, true);
  }

  function startShortcutCapture(page, key) {
    shortcutCapture = key;
    paintShortcuts(page);
    var active = page.querySelector('[data-shortcut-capture="' + CSS.escape(key) + '"]');
    if (active) active.focus();
  }

  async function saveShortcut(page, key, value) {
    try {
      await saveSettings({ [key]: value });
      shortcutCapture = "";
      paintShortcuts(page);
      var row = page.querySelector('[data-shortcut-row="' + CSS.escape(key) + '"]');
      if (row) row.classList.add("is-flash");
    } catch (error) { reportError(error); }
  }
