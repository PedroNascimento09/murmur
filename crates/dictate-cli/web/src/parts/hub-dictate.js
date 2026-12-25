  var dictateFilter = "all";
  var dictateQuery = "";
  var dictateWanted = "", dictatePerf = null;
  var DICTATE_FILTERS = [["all", "All"], ["installed", "Installed"], ["fast", "Fast"], ["accurate", "Accurate"]];

  async function bootDictate() {
    var page = document.getElementById("page");
    await Promise.all([hubLoadSettings(true), hubLoadModels(true), api("/health/perf").then(function (perf) { dictatePerf = perf || null; }).catch(function () {})]);
    paintDictate(page);
  }

  var DICTATE_CLEAN_HINTS = {
    original: 'Your words as spoken. Say "scratch that" or "never mind" and Murmur still drops the retracted part.',
    light: "Removes filler words and fixes punctuation. Keeps your wording.",
    intelligent: "Rewrites with the smart rewrite model. Needs a model on this PC or a cloud key."
  };

  function dictateSpeed() {
    var stt = dictatePerf && dictatePerf.stt_ms;
    var ms = stt && Number(stt.p50 || 0);
    if (!stt || !stt.count || !ms) return null;
    return { ms: ms, count: stt.count, text: ms >= 1000 ? (ms / 1000).toFixed(1) + " s" : Math.round(ms) + " ms", slow: ms >= 3000 };
  }

  function dictateSpeedHtml() {
    var speed = dictateSpeed();
    if (!speed || !speed.slow) return "";
    return (
      '<div class="strip-banner" aria-label="Slow speech model"><span class="dot is-off" aria-hidden="true"></span>' +
      "<div><strong>Slow on this PC</strong> <span>Orders take about " + esc(speed.text) + " to come back as text here (median of the last " + esc(speed.count) + "). Pick a smaller speech model for faster answers.</span></div></div>"
    );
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
    if (!row || !row.installed) return "";
    var meta = ["Free", bytesLabel(row.bytes) + " on this computer", "Runs offline"];
    var speed = dictateSpeed();
    if (speed) meta.push("about " + speed.text + " from speech to text");
    return (
      '<section class="deck-band" aria-label="Active speech model">' +
      '<span class="deck-band-mark">' + icon("mic", 18) + "</span>" +
      '<div class="deck-band-main"><div class="deck-band-title"><strong>' + esc(row.name) + "</strong>" + hubFreeBadge() + (row.id === "parakeet" ? hubPickBadge() : "") + "</div>" +
      '<div class="deck-band-meta"><span class="deck-active"><span class="dot is-ok" aria-hidden="true"></span>Active</span>' +
      meta.map(function (part) { return "<span>" + esc(part) + "</span>"; }).join('<span aria-hidden="true">·</span>') + "</div></div>" +
      '<div class="deck-band-side">' +
      '<button type="button" class="btn btn-sm" data-model-reveal>Show folder</button></div></section>'
    );
  }

  function downloadAction(row) {
    var percent = Math.round(Number(row.progress || 0) * 100);
    if (row.download) {
      return '<span class="model-state">' + percent + '%</span><span class="progress" role="progressbar" aria-label="Downloading" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + percent + '"><span class="progress-bar" style="width:' + Math.max(percent, 8) + '%"></span></span>' +
        '<button type="button" class="btn btn-sm btn-ghost" data-model-cancel>Cancel</button>';
    }
    if (row.installed) return "";
    return '<button type="button" class="btn btn-sm btn-primary" data-model-download="' + esc(row.id) + '">' + icon("download", 12) + " Download now</button>";
  }

  function micRow(settings) {
    return (
      '<div class="row"><div class="row-text"><strong>Microphone</strong><span>Used for the next dictation. Device names appear after Murmur has microphone permission.</span></div>' +
      '<select class="input select" id="dictate-mic" aria-label="Microphone"><option value="">System default</option>' +
      (settings.microphone ? '<option value="' + esc(settings.microphone) + '" selected>' + esc(settings.microphone) + "</option>" : "") + "</select></div>"
    );
  }

  async function fillMicOptions(page) {
    var select = page.querySelector("#dictate-mic");
    if (!select || !navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) return;
    try {
      var devices = (await navigator.mediaDevices.enumerateDevices()).filter(function (device) { return device.kind === "audioinput"; });
      var current = (hub.settings && hub.settings.microphone) || "";
      var list = devices.filter(function (device) { return device.deviceId; });
      var options = '<option value="">System default</option>' + list.map(function (device, index) {
        var name = device.label || "Microphone " + (index + 1);
        return '<option value="' + esc(device.deviceId) + '"' + (device.deviceId === current ? " selected" : "") + ">" + esc(name) + "</option>";
      }).join("");
      if (current && !list.some(function (device) { return device.deviceId === current; })) options += '<option value="' + esc(current) + '" selected>' + esc(current) + "</option>";
      select.innerHTML = options;
    } catch (error) {
      void error;
    }
  }

  function recommendHtml(settings) {
    var row = hubModelRows("stt").filter(function (item) { return item.id === "parakeet"; })[0];
    if (!row || row.id === settings.stt) return "";
    var action = row.installed
      ? '<button type="button" class="btn btn-sm btn-primary" data-model-use="parakeet">Use Parakeet v3</button>'
      : '<button type="button" class="btn btn-sm btn-primary" data-model-download="parakeet">' + icon("download", 12) + " Download Parakeet v3</button>";
    return (
      '<div class="strip-banner" aria-label="Murmur Pick voice model"><span class="dot ' + (row.installed ? "is-ok" : "is-off") + '" aria-hidden="true"></span>' +
      "<div><strong>Murmur Pick</strong> <span>Parakeet v3. About 660 MB. Free. It runs on this computer.</span></div>" +
      '<span class="actions-row">' + action + "</span></div>"
    );
  }

  function dictatePoll(page) {
    laterHub(async function () {
      if (hub.route !== "dictate") return;
      var anyDownload = false;
      var activated = false;
      try {
        await hubLoadModels(true);
        var models = hub.models || {};
        anyDownload = Boolean(models.installing) || hubModelRows("stt").some(function (row) { return row.download; });
        var want = dictateWanted;
        if (want && !anyDownload) {
          dictateWanted = "";
          var done = hubModelRows("stt").filter(function (row) { return row.id === want && row.installed; })[0];
          if (done && !models.dictation_ready) {
            await api("/models/use", { method: "POST", body: JSON.stringify({ id: want }) });
            await Promise.all([hubLoadModels(true), hubLoadSettings(true)]);
            activated = true;
          }
        }
      } catch (error) { reportError(error); }
      if (hub.route !== "dictate") return;
      if (activated) paintDictate(page); else paintDictateGroups(page);
      if (anyDownload) dictatePoll(page);
    }, 1500);
  }

  function paintDictate(page) {
    var settings = hub.settings || {};
    var models = hub.models || {};
    var installing = models.installing || "";
    var anyDownload = Boolean(installing) || hubModelRows("stt").some(function (row) { return row.download; });
    var clean = (settings.intelligence && settings.intelligence.clean) || "light";
    page.innerHTML =
      pageHead("Dictation", "Pick a voice model. One is enough. The download runs in the background.", null) +
      (models.install_error ? '<div class="page-alert" role="alert">' + esc(models.install_error) + "</div>" : "") +
      '<div id="dictate-recommend">' + recommendHtml(settings) + "</div>" +
      '<div id="dictate-active">' + activeDeck(settings.stt) + "</div>" +
      '<div id="dictate-speed">' + dictateSpeedHtml() + "</div>" +
      '<div class="rows" id="dictate-installed">' + renderInstalled(settings.stt, installing, anyDownload) + "</div>" +
      '<details class="catalog"' + (dictateQuery.trim() || dictateFilter !== "all" || !hubModelRows("stt").some(function (row) { return row.installed; }) ? " open" : "") + '><summary>More speech models<span>' + hubModelRows("stt").filter(function (row) { return !row.installed; }).length + " available</span></summary>" +
      '<div class="filter-bar">' +
      '<label class="filter-search">' + icon("search", 13) + '<input class="input" id="dictate-search" type="search" value="' + esc(dictateQuery) + '" placeholder="Search models…" aria-label="Search speech models" /></label>' +
      '<div class="seg filter-seg" role="group" aria-label="Filter models">' +
      DICTATE_FILTERS.map(function (pair) {
        return '<button type="button" class="seg-btn" data-dictate-filter="' + pair[0] + '" aria-pressed="' + (dictateFilter === pair[0] ? "true" : "false") + '">' + esc(pair[1]) + "</button>";
      }).join("") + "</div></div>" +
      '<div id="dictate-groups">' + renderCatalog(installing, anyDownload) + "</div></details>" +
      section("Language", "The voice model detects the spoken language on its own.",
        '<div class="row"><div class="row-text"><strong>Main language</strong><span>Used for cleanup and AI writing.</span></div>' +
        '<select class="input select" id="dictate-language" aria-label="Main language">' +
        LANGUAGES.map(function (pair) { return '<option value="' + pair[0] + '"' + (pair[0] === settings.from ? " selected" : "") + ">" + esc(pair[1]) + "</option>"; }).join("") +
        "</select></div>") +
      section("Output", "How the finished text is delivered.",
        '<div class="row"><div class="row-text"><strong>Insert method</strong><span>Paste is fastest. Type works where paste is blocked.</span></div>' +
        '<div class="seg" id="dictate-insert">' + choiceButtons([["paste", "Paste"], ["type", "Type"], ["clipboard", "Clipboard"]], settings.insert_mode || "paste", "data-insert") + "</div></div>" +
        switchRow("Type while speaking", "live_type", Boolean(settings.live_type), "Insert words while you are still talking.") +
        switchRow("Trailing space", "trailing_space", Boolean(settings.trailing_space), "Add a space after each dictation.") +
        switchRow("Press Enter when done", "submit", Boolean(settings.submit), "Submit chats and commands hands free.")) +
      section("Cleanup level", "What Murmur does with your words after it hears them.",
        '<div class="row"><div class="row-text"><strong>Cleanup level</strong><span>' + esc(DICTATE_CLEAN_HINTS[clean] || DICTATE_CLEAN_HINTS.light) + "</span></div>" +
        '<div class="seg" id="dictate-clean" role="group" aria-label="Cleanup level">' + choiceButtons([["original", "Keep words"], ["light", "Light"], ["intelligent", "Medium"]], clean, "data-clean") + "</div></div>") +
      section("Options", "How dictation behaves while you speak.",
        micRow(settings) +
        switchRow("Tap records", "tap_records", Boolean(settings.tap_records), "On: a short press records at once; press again to stop. Off: a tap opens the options.") +
        '<details class="adv"><summary>More options<span class="adv-state">island and audio</span></summary><div class="adv-body">' +
        switchRow("Compact island", "compact_island", Boolean(settings.compact_island), "Show only the level and timer while recording.") +
        switchRow("Mute audio while dictating", "mute_playing", Boolean(settings.mute_playing), "Pause playback, then restore it.") +
        switchRow("Cancel echo", "echo_cancel", Boolean(settings.echo_cancel), "Let the browser remove speaker sound from the microphone.") +
        "</div></details>");

    bindDictate(page);
    fillMicOptions(page);
    if (anyDownload) dictatePoll(page);
  }

  function modelRow(row, activeId, installing, anyDownload) {
    var active = row.id === activeId;
    var downloading = row.download || installing === row.id;
    var percent = Math.round(Number(row.progress || 0) * 100);
    var side = "";
    if (downloading) {
      side = '<span class="model-state">' + (percent || 0) + '%</span><span class="progress" role="progressbar" aria-label="Downloading" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + (percent || 0) + '"><span class="progress-bar" style="width:' + Math.max(percent, 8) + '%"></span></span>' +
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
      '<div class="model-main"><strong>' + esc(row.name) + "</strong>" + hubFreeBadge() + (row.id === "parakeet" ? hubPickBadge() : "") + "<span>" + esc(row.licence || "speech model") + " · " +
      esc(row.installed ? bytesLabel(row.bytes) : bytesLabel(row.size)) + "</span></div>" +
      '<div class="model-side">' + side + "</div></div>"
    );
  }

  function renderInstalled(activeId, installing, anyDownload) {
    var installed = hubModelRows("stt").filter(function (row) { return row.installed; })
      .sort(function (a, b) { return a.id === activeId ? -1 : b.id === activeId ? 1 : 0; });
    if (!installed.length) return '<p class="empty">No speech model yet. Pick one from the list below, or use the recommended one above.</p>';
    if (installed.length === 1 && installed[0].id === activeId && !installing && !anyDownload) return "";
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
    var recommendHost = page.querySelector("#dictate-recommend");
    if (recommendHost) recommendHost.innerHTML = recommendHtml(settings);
    var activeHost = page.querySelector("#dictate-active");
    if (activeHost) activeHost.innerHTML = activeDeck(settings.stt);
    var speedHost = page.querySelector("#dictate-speed");
    if (speedHost) speedHost.innerHTML = dictateSpeedHtml();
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
        await Promise.all([hubLoadModels(true), hubLoadSettings(true), api("/health/perf").then(function (perf) { dictatePerf = perf || null; }).catch(function () {})]);
      } else if (action === "download") {
        dictateWanted = id;
        try {
          await api("/models/download", { method: "POST", body: JSON.stringify({ id: id }) });
        } catch (error) {
          if (dictateWanted === id) dictateWanted = "";
          throw error;
        }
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
    var mic = page.querySelector("#dictate-mic");
    if (mic) mic.addEventListener("change", async function () {
      try {
        await saveSettings({ microphone: mic.value });
      } catch (error) {
        reportError(error);
        await hubLoadSettings(false).catch(function () {});
        paintDictate(page);
      }
    });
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
    bindChoice(page, "[data-clean]", async function (button) {
      await api("/intelligence", { method: "POST", body: JSON.stringify({ clean: button.dataset.clean }) });
      await hubLoadSettings(true);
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
