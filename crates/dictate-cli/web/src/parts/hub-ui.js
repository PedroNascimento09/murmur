  function reportError(error) {
    var page = document.getElementById("page");
    var text = (error && error.message) || String(error || "That did not work.");
    if (!page) return;
    var box = document.getElementById("page-alert");
    if (!box) {
      box = document.createElement("div");
      box.id = "page-alert";
      box.className = "page-alert";
      box.setAttribute("role", "alert");
      var message = document.createElement("span");
      var close = document.createElement("button");
      close.type = "button";
      close.className = "icon-btn";
      close.setAttribute("aria-label", "Dismiss");
      close.innerHTML = icon("close", 12);
      close.addEventListener("click", function () { box.remove(); });
      box.appendChild(message);
      box.appendChild(close);
      page.insertBefore(box, page.firstChild);
    }
    box.querySelector("span").textContent = text;
    if (box.scrollIntoView) box.scrollIntoView({ block: "nearest" });
  }

  function bytesLabel(count) {
    var value = Number(count || 0);
    if (value <= 0) return "0 MB";
    if (value >= 1e9) return (value / 1e9).toFixed(1) + " GB";
    return Math.round(value / 1e6) + " MB";
  }

  function timeAgo(seconds) {
    var diff = Math.max(0, Math.floor(Date.now() / 1000) - Number(seconds || 0));
    if (diff < 60) return "just now";
    if (diff < 3600) return Math.floor(diff / 60) + " min ago";
    if (diff < 86400) return Math.floor(diff / 3600) + " h ago";
    var date = new Date(Number(seconds) * 1000);
    return date.toLocaleDateString(undefined, { day: "numeric", month: "short" });
  }

  function stamp(seconds) {
    var date = new Date(Number(seconds || 0) * 1000);
    if (Number.isNaN(date.getTime()) || !Number(seconds)) return "";
    var day = String(date.getDate()).padStart(2, "0");
    var month = date.toLocaleDateString(undefined, { month: "short" });
    var hour = String(date.getHours()).padStart(2, "0");
    var min = String(date.getMinutes()).padStart(2, "0");
    return day + " " + month + " " + hour + ":" + min;
  }

  function latencyLabel(ms) {
    var value = Number(ms || 0);
    return value > 0 ? Math.round(value) + "ms" : "";
  }

  async function saveSettings(changes) {
    var saved = await api("/settings", { method: "POST", body: JSON.stringify(changes) });
    hub.settings = saved;
    return saved;
  }

  async function copyText(text) {
    try {
      await navigator.clipboard.writeText(text);
    } catch (error) {
      reportError(new Error("Could not copy to the clipboard."));
    }
  }

  function keysHtml(value) {
    var raw = String(value == null ? "" : value).trim();
    if (!raw) return '<span class="mono small muted">none</span>';
    return raw.split("+").map(function (part) { return "<kbd>" + esc(part.trim()) + "</kbd>"; }).join("");
  }

  function bindSwitches(root, after) {
    root.querySelectorAll("input[data-setting]").forEach(function (input) {
      input.addEventListener("change", async function () {
        var key = input.dataset.setting;
        var body = {};
        body[key] = input.checked;
        try {
          await saveSettings(body);
          if (after) after(key);
        } catch (error) {
          input.checked = !input.checked;
          reportError(error);
        }
      });
    });
  }

  function bindChoice(root, selector, after) {
    root.querySelectorAll(selector).forEach(function (button) {
      button.addEventListener("click", async function () {
        try {
          await after(button);
        } catch (error) {
          reportError(error);
        }
      });
    });
  }

  function switchRow(label, setting, checked, hint) {
    return (
      '<div class="row"><div class="row-text"><strong>' + esc(label) + "</strong>" +
      (hint ? "<span>" + esc(hint) + "</span>" : "") +
      '</div><label class="switch"><input type="checkbox" data-setting="' + esc(setting) + '"' + (checked ? " checked" : "") +
      ' aria-label="' + esc(label) + '" /><span class="switch-track"></span></label></div>'
    );
  }

  function choiceButtons(options, current, attr) {
    return options.map(function (pair) {
      return '<button type="button" class="seg-btn" ' + attr + '="' + esc(pair[0]) + '" aria-pressed="' + (String(pair[0]) === String(current) ? "true" : "false") + '">' + esc(pair[1]) + "</button>";
    }).join("");
  }

  function pageHead(title, subtitle, crumb, side) {
    void crumb;
    return (
      '<header class="page-head"><div class="page-head-main">' +
      "<h1>" + esc(title) + "</h1>" + (subtitle ? "<p>" + esc(subtitle) + "</p>" : "") +
      "</div>" + (side ? '<div class="page-head-side">' + side + "</div>" : "") + "</header>"
    );
  }

  function section(title, note, body, index) {
    void index;
    return (
      '<section class="section"><div class="section-head">' + "<h2>" + esc(title) + "</h2>" +
      (note ? "<p>" + esc(note) + "</p>" : "") + "</div>" + body + "</section>"
    );
  }

  function tabStrip(tabs, active, attr) {
    return (
      '<div class="tabs" role="tablist">' +
      tabs.map(function (tab) {
        return '<button type="button" class="tab" role="tab" ' + attr + '="' + esc(tab[0]) + '" aria-selected="' + (tab[0] === active ? "true" : "false") + '">' + esc(tab[1]) + "</button>";
      }).join("") + "</div>"
    );
  }

  function showTabPanel(page, tabAttr, panelAttr, active) {
    page.querySelectorAll("[" + tabAttr + "]").forEach(function (button) {
      button.setAttribute("aria-selected", button.getAttribute(tabAttr) === active ? "true" : "false");
    });
    page.querySelectorAll("[" + panelAttr + "]").forEach(function (panel) {
      panel.hidden = panel.getAttribute(panelAttr) !== active;
    });
  }

  function bindTabKeys(root, attr) {
    root.querySelectorAll("[" + attr + "]").forEach(function (button) {
      button.addEventListener("keydown", function (event) {
        if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
        var all = Array.prototype.slice.call(root.querySelectorAll("[" + attr + "]"));
        var next = all[(all.indexOf(button) + (event.key === "ArrowRight" ? 1 : all.length - 1)) % all.length];
        event.preventDefault();
        next.focus();
        next.click();
      });
    });
  }

  function errorCard(error) {
    return '<div class="section section-error"><strong>Something went wrong.</strong><p class="section-note">' + esc((error && error.message) || String(error)) + '</p><button type="button" class="btn btn-sm" data-retry-route>Try again</button></div>';
  }

  function revealFolder(path) {
    if (!path) {
      reportError(new Error("The folder is not known yet."));
      return Promise.resolve();
    }
    return hubInvoke("open_folder", { path: path }).catch(function () {
      reportError(new Error("Show folder works only inside the Murmur app."));
    });
  }

  async function revealModelsFolder() {
    try {
      var diag = await api("/api/diagnostics");
      await revealFolder(diag && diag.models_dir);
    } catch (error) {
      reportError(error);
    }
  }

  var DOT_CHARACTERS = [
    ["blue", "Blue", "#3b93f2"],
    ["lime", "Lime", "#79c93f"],
    ["coral", "Coral", "#ef6a52"],
    ["lilac", "Lilac", "#8a63ea"],
    ["mint", "Mint", "#4fc79a"],
    ["yellow", "Yellow", "#e8b93a"],
    ["pink", "Pink", "#f57fb4"],
    ["rose", "Rose", "#ee5a8a"],
    ["snow", "Snow", "#dde6f2"],
    ["jade", "Jade", "#4ec27a"],
    ["peach", "Peach", "#f49a5c"]
  ];

  function dotCharacter(name) {
    return DOT_CHARACTERS.filter(function (row) { return row[0] === name; })[0] || DOT_CHARACTERS[0];
  }

  Dots.mount = function (root) {
    root.querySelectorAll("[data-dot]").forEach(function (host) {
      if (!host.__dot) host.__dot = Dots.create(host, host.dataset.dot);
    });
  };

  function companionApply(prefs) {
    var next = companionPrefsSave(prefs);
    var inside = Boolean(window.__TAURI__ || window.__TAURI_INTERNALS__);
    if (!inside) return Promise.resolve(next);
    var command = next.on ? "show_companion" : "hide_companion";
    var args = next.on ? { position: next.position } : {};
    return hubInvoke(command, args).then(function () { return next; }, function (error) { reportError(error); return next; });
  }

  function companionSetOn(on) {
    return companionApply(Object.assign(companionPrefs(), { on: Boolean(on) }));
  }

  function companionSync() {
    var prefs = companionPrefs();
    if (prefs.on || !(window.__TAURI__ || window.__TAURI_INTERNALS__)) return Promise.resolve(prefs);
    return hubInvoke("companion_visible").then(function (visible) {
      return visible ? companionPrefsSave(Object.assign(prefs, { on: true })) : prefs;
    }).catch(function () { return prefs; });
  }
