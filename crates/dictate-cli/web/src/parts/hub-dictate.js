  var dictateFilter = "all";
  var dictateQuery = "";
  var DICTATE_FILTERS = [["all", "All"], ["installed", "Installed"], ["fast", "Fast"], ["accurate", "Accurate"]];

  async function bootDictate() {
    var page = document.getElementById("page");
    await Promise.all([hubLoadSettings(true), hubLoadModels(true)]);
    paintDictate(page);
  }

  function rowBytes(row) {
    var raw = Number(row.bytes || row.size || 0);
    return raw > 1e7 ? raw : 0;
  }

  function matchesDictateFilter(row) {
    if (dictateFilter === "installed") return Boolean(row.installed);
    if (dictateFilter === "fast") {
      var bytes = rowBytes(row);
      return bytes > 0 && bytes <= 900e6;
    }
    if (dictateFilter === "accurate") return rowBytes(row) >= 900e6;
    return true;
  }

  function matchesDictateQuery(row) {
    var query = dictateQuery.trim().toLowerCase();
    if (!query) return true;
    return (row.name + " " + row.id + " " + (row.licence || "")).toLowerCase().indexOf(query) !== -1;
  }

  function activeDeck(activeId) {
    var row = hubModelRows("stt").filter(function (item) { return item.id === activeId; })[0];
    if (!row) return "";
    var meta = ["free", row.installed ? bytesLabel(row.bytes) + " on this computer" : bytesLabel(row.size) + " to download", "runs offline"];
    return (
      '<section class="deck-band" aria-label="Active speech model">' +
      '<span class="deck-band-mark">' + icon("mic", 18) + "</span>" +
      '<div class="deck-band-main"><div class="deck-band-title"><strong>' + esc(row.name) + "</strong>" + hubFreeBadge() + "</div>" +
      '<div class="deck-band-meta"><span class="deck-active"><span class="dot' + (row.installed ? " is-ok" : " is-off") + '" aria-hidden="true"></span>' + (row.installed ? "Active" : "Not installed") + "</span>" +
      meta.map(function (part) { return "<span>" + esc(part) + "</span>"; }).join('<span aria-hidden="true">·</span>') + "</div></div>" +
      '<div class="deck-band-side">' + downloadAction(row) +
      '<button type="button" class="btn btn-sm" data-model-copyid="' + esc(row.id) + '">Copy ID</button>' +
      '<button type="button" class="btn btn-sm" data-model-reveal>Reveal folder</button></div></section>'
    );
  }

  function downloadAction(row) {
    var percent = Math.round(Number(row.progress || 0) * 100);
    if (row.download) {
      return '<span class="model-state">' + percent + '%</span><span class="progress" aria-label="Downloading"><span class="progress-bar" style="width:' + (percent || 8) + '%"></span></span>' +
        '<button type="button" class="btn btn-sm btn-ghost" data-model-cancel>Cancel</button>';
    }
    if (row.installed) return "";
    return '<button type="button" class="btn btn-sm btn-primary" data-model-download="' + esc(row.id) + '">' + icon("download", 12) + " Download now</button>";
  }

  function recommendHtml(settings) {
    var row = hubModelRows("stt").filter(function (item) { return item.id === "parakeet"; })[0];
    if (!row || row.id === settings.stt) return "";
    var action = row.installed
      ? '<button type="button" class="btn btn-sm btn-primary" data-model-use="parakeet">Use Parakeet v3</button>'
      : '<button type="button" class="btn btn-sm btn-primary" data-model-download="parakeet">' + icon("download", 12) + " Download Parakeet v3</button>";
    return (
      '<div class="strip-banner" aria-label="Recommended voice model"><span class="dot ' + (row.installed ? "is-ok" : "is-off") + '" aria-hidden="true"></span>' +
      "<div><strong>Recommended</strong> <span>Parakeet v3. About 660 MB. Free. It runs on this computer.</span></div>" +
      '<span class="actions-row">' + action + "</span></div>"
    );
  }

  function paintDictate(page) {
    var settings = hub.settings || {};
    var models = hub.models || {};
    var installing = models.installing || "";
    var anyDownload = Boolean(installing) || hubModelRows("stt").some(function (row) { return row.download; });
    page.innerHTML =
      pageHead("Dictation", "Pick a voice model. One is enough. The download runs in the background.", null) +
      (models.install_error ? '<div class="page-alert" role="alert">' + esc(models.install_error) + "</div>" : "") +
      recommendHtml(settings) +
      activeDeck(settings.stt) +
      '<div class="rows" id="dictate-installed">' + renderInstalled(settings.stt, installing, anyDownload) + "</div>" +
      '<details class="catalog"' + (dictateQuery.trim() || dictateFilter !== "all" || !hubModelRows("stt").some(function (row) { return row.installed; }) ? " open" : "") + '><summary>More speech models<span>' + hubModelRows("stt").filter(function (row) { return !row.installed; }).length + " available</span></summary>" +
      '<div class="filter-bar">' +
      '<label class="filter-search">' + icon("search", 13) + '<input class="input" id="dictate-search" type="search" value="' + esc(dictateQuery) + '" placeholder="Search models…" aria-label="Search speech models" /></label>' +
      '<div class="seg filter-seg" role="group" aria-label="Filter models">' +
      DICTATE_FILTERS.map(function (pair) {
        return '<button type="button" class="seg-btn" data-dictate-filter="' + pair[0] + '" aria-pressed="' + (dictateFilter === pair[0] ? "true" : "false") + '">' + esc(pair[1]) + "</button>";
      }).join("") + "</div></div>" +
      '<div id="dictate-groups">' + renderCatalog(installing, anyDownload) + "</div></details>" +
      section("Language", "The language you speak. Murmur can also guess it for you.",
        '<div class="row"><div class="row-text"><strong>Spoken language</strong></div>' +
        '<select class="input select" id="dictate-language" aria-label="Spoken language">' +
        LANGUAGES.map(function (pair) { return '<option value="' + pair[0] + '"' + (pair[0] === settings.from ? " selected" : "") + ">" + esc(pair[1]) + "</option>"; }).join("") +
        "</select></div>" +
        switchRow("Detect spoken language", "auto_language", Boolean(settings.auto_language), "Guess the language from each dictation.")) +
      section("Output", "how the finished text is delivered",
        '<div class="row"><div class="row-text"><strong>Insert method</strong><span>Paste is fastest. Type works where paste is blocked.</span></div>' +
        '<div class="seg" id="dictate-insert">' + choiceButtons([["paste", "Paste"], ["type", "Type"], ["clipboard", "Clipboard"]], settings.insert_mode || "paste", "data-insert") + "</div></div>" +
        switchRow("Type while speaking", "live_type", Boolean(settings.live_type), "Insert words while you are still talking.") +
        switchRow("Trailing space", "trailing_space", Boolean(settings.trailing_space), "Add a space after each dictation.") +
        switchRow("Press Enter when done", "submit", Boolean(settings.submit), "Submit chats and commands hands free.") +
        switchRow("Sounds", "sounds", settings.sounds !== false, "Play a short tone on start, done and errors."));

    bindDictate(page);
    if (anyDownload) {
      laterHub(async function () {
        if (hub.route !== "dictate") return;
        try {
          await hubLoadModels(true);
          if (hub.route === "dictate") paintDictate(page);
        } catch (error) { void error; }
      }, 1500);
    }
  }

  function modelRow(row, activeId, installing, anyDownload) {
    var active = row.id === activeId;
    var downloading = row.download || installing === row.id;
    var percent = Math.round(Number(row.progress || 0) * 100);
    var side = "";
    if (downloading) {
      side = '<span class="model-state">' + (percent || 0) + '%</span><span class="progress" aria-label="Downloading"><span class="progress-bar" style="width:' + (percent || 8) + '%"></span></span>' +
        '<button type="button" class="btn btn-sm btn-ghost" data-model-cancel>Cancel</button>';
    } else if (active && row.installed) {
      side = '<span class="model-state"><span class="dot is-ok" aria-hidden="true"></span>Active</span>';
    } else if (row.installed) {
      side = '<button type="button" class="btn btn-sm" data-model-use="' + esc(row.id) + '">Use</button>';
    } else {
      side = '<button type="button" class="btn btn-sm" data-model-download="' + esc(row.id) + '"' + (anyDownload && !downloading ? " disabled" : "") + ">" + icon("download", 12) + " Download</button>";
    }
    return (
      '<div class="model-row' + (active ? " is-active" : "") + '" data-model="' + esc(row.id) + '" data-installed="' + (row.installed ? "1" : "0") + '" data-active="' + (active ? "1" : "0") + '">' +
      '<div class="model-main"><strong>' + esc(row.name) + "</strong>" + hubFreeBadge() + "<span>" + esc(row.licence || "speech model") + " · " +
      esc(row.installed ? bytesLabel(row.bytes) : bytesLabel(row.size)) + "</span></div>" +
      '<div class="model-side">' + side + "</div></div>"
    );
  }

  function renderInstalled(activeId, installing, anyDownload) {
    var installed = hubModelRows("stt").filter(function (row) { return row.installed; })
      .sort(function (a, b) { return a.id === activeId ? -1 : b.id === activeId ? 1 : 0; });
    if (!installed.length) return '<p class="empty">No speech model yet. Pick one from the list below, or use the recommended one above.</p>';
    return installed.map(function (row) { return modelRow(row, activeId, installing, anyDownload); }).join("");
  }

  function renderCatalog(installing, anyDownload) {
    var shown = hubModelRows("stt").filter(function (row) {
      return !row.installed && matchesDictateFilter(row) && matchesDictateQuery(row);
    });
    if (!shown.length) return '<p class="empty">No model matches.</p>';
    return shown.map(function (row) { return modelRow(row, hub.settings && hub.settings.stt, installing, anyDownload); }).join("");
  }

  function paintDictateGroups(page) {
    var settings = hub.settings || {};
    var models = hub.models || {};
    var installing = models.installing || "";
    var anyDownload = Boolean(installing) || hubModelRows("stt").some(function (row) { return row.download; });
    var host = page.querySelector("#dictate-groups");
    if (host) host.innerHTML = renderCatalog(installing, anyDownload);
    var installedHost = page.querySelector("#dictate-installed");
    if (installedHost) installedHost.innerHTML = renderInstalled(settings.stt, installing, anyDownload);
    page.querySelectorAll("[data-dictate-filter]").forEach(function (button) {
      button.setAttribute("aria-pressed", button.dataset.dictateFilter === dictateFilter ? "true" : "false");
    });
  }

  function modelMenu(row, page) {
    var installed = Boolean(row.installed);
    var active = Boolean(row.active);
    return [
      { label: "Set active", disabled: active || !installed, run: function () { modelAction(page, "use", row.id); } },
      { label: "Copy ID", hint: row.id, run: function () { copyText(row.id); } },
      { label: "Reveal folder", run: function () { revealModelsFolder(); } },
      null,
      { label: "Remove", danger: true, disabled: !installed || active, run: function () { modelAction(page, "remove", row.id); } }
    ];
  }

  async function modelAction(page, action, id) {
    try {
      if (action === "use") {
        await api("/models/use", { method: "POST", body: JSON.stringify({ id: id }) });
        await Promise.all([hubLoadModels(true), hubLoadSettings(true)]);
      } else if (action === "download") {
        await api("/models/download", { method: "POST", body: JSON.stringify({ id: id }) });
        await hubLoadModels(true);
      } else if (action === "cancel") {
        await api("/models/cancel", { method: "POST" });
        await hubLoadModels(true);
      } else {
        await api("/models/remove", { method: "POST", body: JSON.stringify({ id: id }) });
        await hubLoadModels(true);
      }
      paintDictate(page);
    } catch (error) { reportError(error); }
  }

  function bindDictate(page) {
    var language = page.querySelector("#dictate-language");
    if (language) language.addEventListener("change", async function () {
      try {
        await saveSettings({ from: language.value });
      } catch (error) { reportError(error); }
    });
    bindSwitches(page);
    bindChoice(page, "[data-insert]", async function (button) {
      await saveSettings({ insert_mode: button.dataset.insert });
      paintDictate(page);
    });
    var search = page.querySelector("#dictate-search");
    if (search) search.addEventListener("input", function () {
      dictateQuery = search.value;
      paintDictateGroups(page);
    });
    bindChoice(page, "[data-dictate-filter]", function (button) {
      dictateFilter = button.dataset.dictateFilter;
      paintDictateGroups(page);
    });
    page.onclick = function (event) {
      var copyId = event.target.closest("[data-model-copyid]");
      if (copyId) { copyText(copyId.dataset.modelCopyid); return; }
      if (event.target.closest("[data-model-reveal]")) { revealModelsFolder(); return; }
      var button = event.target.closest("[data-model-use],[data-model-download],[data-model-remove],[data-model-cancel]");
      if (!button) return;
      if (button.hasAttribute("data-model-use")) modelAction(page, "use", button.dataset.modelUse);
      else if (button.hasAttribute("data-model-download")) modelAction(page, "download", button.dataset.modelDownload);
      else if (button.hasAttribute("data-model-cancel")) modelAction(page, "cancel", "");
      else modelAction(page, "remove", button.dataset.modelRemove);
    };
    page.oncontextmenu = function (event) {
      var node = event.target.closest("[data-model]");
      if (!node) return;
      var row = hubModelRows("stt").filter(function (item) { return item.id === node.dataset.model; })[0];
      if (!row) return;
      row.active = node.dataset.active === "1";
      openContextMenu(event, modelMenu(row, page));
    };
  }
