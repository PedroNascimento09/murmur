  var historyEditing = "";
  var historyStarOnly = false;
  var historyQuery = "";
  var historySelected = "";
  var historyView = "clean";
  var historySuggestions = {};

  async function bootHistory() {
    var page = document.getElementById("page");
    var results = await Promise.allSettled([
      api("/history?limit=200").then(function (items) { hub.history = items || []; }),
      hubLoadSettings(true)
    ]);
    if (results[0].status === "rejected") throw results[0].reason;
    paintHistory(page);
  }

  function historyLanguage(entry) {
    return entry.from ? hubLanguageName(entry.from) : "Unknown";
  }

  function entryMenu(entry, refresh) {
    return [
      { label: "Copy", hint: "Ctrl C", run: function () { copyText(entry.text || ""); } },
      {
        label: entry.favourite ? "Unstar" : "Star",
        run: function () {
          api("/history/favourite", { method: "POST", body: JSON.stringify({ id: entry.id, value: !entry.favourite }) })
            .then(function (reply) {
              var item = reply && reply.item;
              if (item) hub.history = (hub.history || []).map(function (row) { return row.id === item.id ? item : row; });
              refresh();
            }).catch(reportError);
        }
      },
      {
        label: "Send to Notes",
        run: function () {
          api("/notes", { method: "POST", body: JSON.stringify({ text: entry.text || "" }) }).then(function (reply) {
            if (reply && reply.notes) hub.notes = reply.notes;
          }).catch(reportError);
        }
      },
      (function () {
        var style = (hub.settings && hub.settings.style) || "";
        return {
          label: "Apply saved tone",
          hint: style ? hubToneInfo(style).label : "no tone saved",
          disabled: !style,
          run: function () {
            api("/history/restyle", { method: "POST", body: JSON.stringify({ id: entry.id, style: style }) }).then(function (reply) {
              var item = reply && reply.item;
              if (item) hub.history = (hub.history || []).map(function (row) { return row.id === item.id ? item : row; });
              refresh();
            }).catch(reportError);
          }
        };
      })(),
      null,
      {
        label: "Delete",
        danger: true,
        run: function () {
          api("/history/delete", { method: "POST", body: JSON.stringify({ id: entry.id }) }).then(function () {
            hub.history = (hub.history || []).filter(function (row) { return row.id !== entry.id; });
            if (historySelected === entry.id) historySelected = "";
            refresh();
          }).catch(reportError);
        }
      }
    ];
  }

  function paintHistory(page) {
    page.innerHTML =
      pageHead("History", "Your dictations, newest first. Nothing leaves this computer.", null) +
      '<div class="history-toolbar">' +
      '<label class="filter-search">' + icon("search", 13) + '<input class="input" id="history-search" type="search" value="' + esc(historyQuery) + '" placeholder="Search dictations…" aria-label="Search dictations" /></label>' +
      '<label class="switch"><input type="checkbox" id="history-stars"' + (historyStarOnly ? " checked" : "") + ' /><span class="switch-track"></span><span>Starred</span></label>' +
      '<span class="spacer"></span><button type="button" class="btn btn-sm" id="history-export">' + icon("download", 12) + ' Export Markdown</button>' +
      '<button type="button" class="btn btn-sm btn-ghost" id="history-clear">Clear</button></div>' +
      '<div class="history-layout">' +
      '<div class="history-sheet" id="history-sheet">' +
      '<div class="history-cols" aria-hidden="true"><span>When</span><span>Dictation</span><span>Language</span><span>Latency</span></div>' +
      '<div class="history-list" id="history-list" aria-label="Dictations">' + historyRowsHtml() + "</div></div>" +
      '<div id="history-inspector">' + historyInspectorHtml() + "</div></div>";
    bindHistory(page);
  }

  function historyRowsHtml() {
    var entries = hub.history || [];
    var query = historyQuery.trim().toLowerCase();
    var shown = entries.filter(function (entry) {
      var haystack = String(entry.text || "") + " " + String(entry.raw || "");
      return (!historyStarOnly || entry.favourite) && (!query || haystack.toLowerCase().indexOf(query) !== -1);
    });
    if (!entries.length) return '<p class="empty history-empty">No dictations yet. Press the shortcut in any app and they land here.</p>';
    if (!shown.length) return '<p class="empty history-empty">No dictation matches this search.</p>';
    return shown.map(renderHistoryRow).join("");
  }

  function historyInspectorHtml() {
    var entry = (hub.history || []).filter(function (row) { return row.id === historySelected; })[0];
    if (!entry) return '<aside class="history-inspector is-empty" aria-label="Inspector"><span class="inspector-empty-mark">' + icon("clock", 16) + '</span><strong>Select a dictation</strong><p>Pick a row to compare the raw transcript with the cleaned text and see its latency.</p></aside>';
    var raw = entry.raw || entry.text || "";
    var clean = entry.text || "";
    var showingRaw = historyView === "raw";
    var shown = showingRaw ? raw : clean;
    return (
      '<aside class="history-inspector" role="region" aria-label="Selected dictation">' +
      '<div class="inspector-head"><div class="inspector-meta">' +
      '<span class="row-val">' + esc(stamp(entry.at)) + "</span>" +
      '<span class="row-val">' + esc(latencyLabel(entry.latency_ms) || "No latency") + "</span>" +
      "<span>" + esc(historyLanguage(entry)) + "</span>" +
      (entry.app ? "<span>" + esc(entry.app) + "</span>" : "") +
      "</div>" +
      '<div class="seg inspector-view" role="group" aria-label="Text view">' +
      '<button type="button" class="seg-btn" data-history-view="clean" aria-pressed="' + (showingRaw ? "false" : "true") + '">Cleaned</button>' +
      '<button type="button" class="seg-btn" data-history-view="raw" aria-pressed="' + (showingRaw ? "true" : "false") + '"' + (raw === clean ? ' title="The raw transcript matches the cleaned text."' : "") + ">Raw</button></div></div>" +
      '<p class="history-inspector-text">' + esc(shown) + "</p>" +
      historySuggestionsHtml(entry) +
      '<div class="history-inspector-actions">' +
      '<button type="button" class="btn btn-sm" data-history-copy="' + esc(shown) + '">' + icon("copy", 12) + " Copy</button>" +
      '<button type="button" class="btn btn-sm' + (entry.favourite ? " is-on" : "") + '" data-history-fav="' + esc(entry.id || "") + '" data-fav="' + (entry.favourite ? "1" : "0") + '">' + icon("star", 12) + " " + (entry.favourite ? "Unstar" : "Star") + "</button>" +
      '<button type="button" class="btn btn-sm" data-history-notes="' + esc(entry.id || "") + '">' + icon("chat", 12) + " Send to Notes</button>" +
      '<button type="button" class="btn btn-sm" data-history-edit="' + esc(entry.id || "") + '">' + icon("pen", 12) + " Edit</button>" +
      '<span class="spacer"></span>' +
      '<button type="button" class="btn btn-sm btn-danger btn-ghost" data-history-drop="' + esc(entry.id || "") + '">' + icon("trash", 12) + " Delete</button></div></aside>"
    );
  }

  function historySuggestionsHtml(entry) {
    var items = historySuggestions[entry.id] || [];
    if (!items.length) return "";
    return '<div class="history-suggestions"><strong>Learn this spelling</strong>' + items.map(function (item) {
      var key = String(item.heard || "") + " " + String(item.written || "");
      var done = Boolean(item.added);
      return '<div class="history-suggestion">' + icon("check", 12) + '<span>Murmur heard <b>' + esc(item.heard) + '</b>, you wrote <b>' + esc(item.written) + '</b>.</span>' +
        (done ? '<span class="history-suggestion-done">Added to Vocabulary</span>' : '<button type="button" class="btn btn-sm btn-primary" data-history-accept data-heard="' + esc(item.heard || "") + '" data-written="' + esc(item.written || "") + '" data-key="' + esc(key) + '">Accept</button>') + "</div>";
    }).join("") + "</div>";
  }

  function paintHistoryList(page) {
    var list = page.querySelector("#history-list");
    if (list) list.innerHTML = historyRowsHtml();
    var inspector = page.querySelector("#history-inspector");
    if (inspector) inspector.innerHTML = historyInspectorHtml();
  }

  function renderHistoryRow(entry) {
    var id = entry.id || "";
    var editing = Boolean(historyEditing) && historyEditing === id;
    var selected = historySelected === id;
    if (editing) {
      return (
        '<article class="history-item is-editing" data-history="' + esc(id) + '">' +
        '<div class="history-edit"><textarea class="input textarea" id="history-edit-text" rows="3">' + esc(entry.text || "") + "</textarea>" +
        '<div class="actions-row"><span class="spacer"></span><button type="button" class="btn btn-sm btn-ghost" data-history-edit-cancel>Cancel</button>' +
        '<button type="button" class="btn btn-sm btn-primary" data-history-edit-save="' + esc(id) + '">Save</button></div></div></article>'
      );
    }
    var language = historyLanguage(entry);
    var latency = latencyLabel(entry.latency_ms) || "—";
    return (
      '<article class="history-item' + (selected ? " is-selected" : "") + '" data-history="' + esc(id) + '">' +
      '<span class="history-when">' + esc(stamp(entry.at)) + "</span>" +
      '<div class="history-body"><button type="button" class="history-text" data-history-select="' + esc(id) + '" aria-expanded="' + (selected ? "true" : "false") + '">' + esc(entry.text || "") + "</button></div>" +
      '<span class="history-lang">' + esc(language) + "</span>" +
      '<span class="history-lat">' + esc(latency) + "</span></article>"
    );
  }

  function bindHistory(page) {
    var clearTimer = 0;
    var search = page.querySelector("#history-search");
    if (search) search.addEventListener("input", function () {
      historyQuery = search.value;
      paintHistoryList(page);
    });
    var stars = page.querySelector("#history-stars");
    if (stars) stars.addEventListener("change", function () {
      historyStarOnly = stars.checked;
      paintHistoryList(page);
    });
    var sheet = page.querySelector("#history-sheet");
    if (sheet) sheet.addEventListener("contextmenu", function (event) {
      var row = event.target.closest("[data-history]");
      if (!row) return;
      var entry = (hub.history || []).filter(function (item) { return item.id === row.dataset.history; })[0];
      if (entry) openContextMenu(event, entryMenu(entry, function () { paintHistoryList(page); }));
    });
    var layout = page.querySelector(".history-layout");
    if (layout) {
      layout.addEventListener("click", async function (event) {
        var viewButton = event.target.closest("[data-history-view]");
        if (viewButton) {
          historyView = viewButton.dataset.historyView;
          paintHistoryList(page);
          return;
        }
        var button = event.target.closest("[data-history-select],[data-history-copy],[data-history-fav],[data-history-notes],[data-history-edit],[data-history-drop],[data-history-edit-cancel],[data-history-edit-save],[data-history-accept]");
        if (!button) {
          var row = event.target.closest(".history-item:not(.is-editing)");
          if (!row) return;
          historySelected = historySelected === row.dataset.history ? "" : row.dataset.history;
          historyView = "clean";
          paintHistoryList(page);
          return;
        }
        try {
          if (button.hasAttribute("data-history-select")) {
            var picked = button.dataset.historySelect;
            historySelected = historySelected === picked ? "" : picked;
            historyView = "clean";
            paintHistoryList(page);
            var again = page.querySelector('[data-history-select="' + CSS.escape(picked) + '"]');
            if (again) again.focus();
            return;
          }
          if (button.hasAttribute("data-history-copy")) {
            await copyText(button.dataset.historyCopy);
            button.textContent = "Copied";
            return;
          }
          if (button.hasAttribute("data-history-notes")) {
            var entry = (hub.history || []).filter(function (row) { return row.id === button.dataset.historyNotes; })[0];
            if (!entry) return;
            var noteReply = await api("/notes", { method: "POST", body: JSON.stringify({ text: entry.text || "" }) });
            if (noteReply && noteReply.notes) hub.notes = noteReply.notes;
            button.innerHTML = icon("check", 12) + " Sent to Notes";
            button.disabled = true;
            return;
          }
          if (button.hasAttribute("data-history-fav")) {
            var value = button.dataset.fav !== "1";
            var reply = await api("/history/favourite", { method: "POST", body: JSON.stringify({ id: button.dataset.historyFav, value: value }) });
            var item = reply && reply.item;
            if (item) hub.history = (hub.history || []).map(function (row) { return row.id === item.id ? item : row; });
            paintHistoryList(page);
            return;
          }
          if (button.hasAttribute("data-history-edit")) {
            historyEditing = button.dataset.historyEdit;
            paintHistoryList(page);
            var area = page.querySelector("#history-edit-text");
            if (area) area.focus();
            return;
          }
          if (button.hasAttribute("data-history-edit-cancel")) {
            historyEditing = "";
            paintHistoryList(page);
            return;
          }
          if (button.hasAttribute("data-history-edit-save")) {
            var field = page.querySelector("#history-edit-text");
            var saved = await api("/history/edit", { method: "POST", body: JSON.stringify({ id: button.dataset.historyEditSave, text: field ? field.value : "" }) });
            var edited = saved && saved.item;
            if (edited) hub.history = (hub.history || []).map(function (row) { return row.id === edited.id ? edited : row; });
            var found = (saved && saved.suggestions) || [];
            if (found.length) historySuggestions[button.dataset.historyEditSave] = found;
            historyEditing = "";
            historySelected = button.dataset.historyEditSave;
            paintHistoryList(page);
            return;
          }
          if (button.hasAttribute("data-history-accept")) {
            var heard = button.dataset.heard || "";
            var written = button.dataset.written || "";
            await api("/vocabulary/accept", { method: "POST", body: JSON.stringify({ heard: heard, written: written }) });
            var items = historySuggestions[historySelected] || [];
            items.forEach(function (item) { if (String(item.heard || "") + " " + String(item.written || "") === button.dataset.key) item.added = true; });
            paintHistoryList(page);
            return;
          }
          await api("/history/delete", { method: "POST", body: JSON.stringify({ id: button.dataset.historyDrop }) });
          hub.history = (hub.history || []).filter(function (entry) { return entry.id !== button.dataset.historyDrop; });
          if (historySelected === button.dataset.historyDrop) historySelected = "";
          paintHistoryList(page);
        } catch (error) { reportError(error); }
      });
    }
    var clear = page.querySelector("#history-clear");
    if (clear) clear.addEventListener("click", async function () {
      if (clear.dataset.armed !== "1") {
        clear.dataset.armed = "1";
        clear.textContent = "Confirm clear";
        clear.classList.add("is-danger");
        clearTimer = setTimeout(function () {
          clear.dataset.armed = "0";
          clear.textContent = "Clear";
          clear.classList.remove("is-danger");
        }, 3200);
        return;
      }
      clearTimeout(clearTimer);
      clear.dataset.armed = "0";
      clear.textContent = "Clear";
      clear.classList.remove("is-danger");
      try {
        await api("/history/clear", { method: "POST" });
        hub.history = [];
        historySelected = "";
        paintHistoryList(page);
      } catch (error) { reportError(error); }
    });
    var exportBtn = page.querySelector("#history-export");
    if (exportBtn) exportBtn.addEventListener("click", async function () {
      try {
        var response = await fetch("/history/export?plain=1", { headers: { "x-dictate-token": token } });
        if (!response.ok) throw await failureOf(response, "Export failed.");
        var blob = await response.blob();
        var url = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = "murmur-dictations.md";
        link.click();
        URL.revokeObjectURL(url);
      } catch (error) { reportError(error); }
    });
  }
