  var HUB_GROUPS = [
    ["Workspace", [[ "home", "Home", "home" ], [ "history", "History", "clock" ], [ "notes", "Notes", "chat" ]]],
    ["Voice", [[ "dictate", "Dictation", "mic" ], [ "post", "Cleanup", "waves" ], [ "writer", "AI Writer", "pen" ]]],
    ["System", [[ "companion", "Murmur", "blob" ], [ "shortcuts", "Shortcuts", "keyboard" ], [ "settings", "Settings", "sliders" ], [ "privacy", "Privacy", "globe" ]]]
  ];
  var PAGES = {
    welcome: bootWelcome,
    home: bootHome,
    dictate: bootDictate,
    post: bootPost,
    writer: bootWriter,
    companion: bootCompanion,
    history: bootHistory,
    notes: bootNotes,
    shortcuts: bootShortcuts,
    settings: bootSettings,
    privacy: bootPrivacy
  };
  var railState = null;
  var railMarkerY = null;
  var railMarkerNode = null;

  function railPrefs() {
    if (railState) return railState;
    railState = { pinned: "", hidden: [], collapsed: [] };
    try {
      var raw = JSON.parse(localStorage.getItem("murmur.rail") || "{}");
      if (raw && typeof raw === "object") {
        if (typeof raw.pinned === "string") railState.pinned = raw.pinned;
        if (Array.isArray(raw.hidden)) railState.hidden = raw.hidden;
        if (Array.isArray(raw.collapsed)) railState.collapsed = raw.collapsed;
      }
    } catch (error) {
      void error;
    }
    return railState;
  }

  function saveRailPrefs(patch) {
    var next = Object.assign(railPrefs(), patch);
    railState = { pinned: next.pinned || "", hidden: next.hidden || [], collapsed: next.collapsed || [] };
    try {
      localStorage.setItem("murmur.rail", JSON.stringify(railState));
    } catch (error) {
      void error;
    }
    renderRail();
  }

  function railItem(item) {
    var prefs = railPrefs();
    return (
      '<button type="button" class="rail-item" data-route="' + item[0] + '"' +
      (hub.route === item[0] ? ' aria-current="page"' : "") + ">" +
      icon(item[2], 15) + "<span>" + esc(item[1]) + "</span>" +
      (prefs.pinned === item[0] ? '<span class="rail-pin" aria-label="Pinned"></span>' : "") + "</button>"
    );
  }

  function railRouteIds() {
    var ids = [];
    HUB_GROUPS.forEach(function (group) { group[1].forEach(function (item) { ids.push(item[0]); }); });
    return ids;
  }

    function railMarkerPlace(rail) {
    var marker = rail.querySelector(".rail-marker");
    if (!marker) return;
    var active = rail.querySelector('.rail-item[aria-current="page"]');
    if (!active) {
      railMarkerY = null;
      marker.style.opacity = "0";
      return;
    }
    var y = Math.round(active.getBoundingClientRect().top - rail.getBoundingClientRect().top - rail.clientTop + rail.scrollTop + (active.offsetHeight - 22) / 2);
    if (y === railMarkerY && marker.style.opacity === "1") return;
    if (railMarkerY === null) {
      marker.style.transition = "none";
      marker.style.transform = "translateY(" + y + "px)";
      marker.style.opacity = "1";
      void marker.offsetWidth;
      marker.style.transition = "";
    } else {
      marker.style.transform = "translateY(" + y + "px)";
      marker.style.opacity = "1";
    }
    railMarkerY = y;
  }

  function renderRail() {
    var rail = document.getElementById("rail");
    if (!rail) return;
    var prefs = railPrefs();
    if (!railMarkerNode) railMarkerNode = document.createElement("span");
    railMarkerNode.className = "rail-marker";
    railMarkerNode.setAttribute("aria-hidden", "true");
    rail.innerHTML
 =
      HUB_GROUPS.map(function (group) {
        var key = group[0].toLowerCase();
        var open = prefs.collapsed.indexOf(key) === -1;
        var items = group[1].filter(function (item) { return prefs.hidden.indexOf(item[0]) === -1; });
        items.sort(function (a, b) {
          if (prefs.pinned === a[0]) return -1;
          if (prefs.pinned === b[0]) return 1;
          return 0;
        });
        return (
          '<button type="button" class="rail-group" data-rail-group="' + key + '" aria-expanded="' + (open ? "true" : "false") + '">' +
          icon("chevron", 10) + "<span>" + esc(group[0]) + "</span></button>" +
          '<nav class="rail-items" aria-label="' + esc(group[0]) + '"' + (open ? "" : " hidden") + ">" + items.map(railItem).join("") + "</nav>"
        );
      }).join("") +
      '<div class="rail-foot"><span class="rail-version">' + esc(hubVersionLabel()) + "</span>" +
      '<button type="button" class="rail-icon" data-open-shortcuts aria-label="Keyboard shortcuts" title="Keyboard shortcuts">' + icon("keyboard", 14) + "</button></div>";
    rail.appendChild(railMarkerNode);
    railMarkerPlace(rail);
    rail.querySelectorAll("[data-route]").forEach(function (button) {
      button.addEventListener("click", function () { location.hash = "#/" + button.dataset.route; });
    });
    rail.querySelectorAll("[data-rail-group]").forEach(function (button) {
      button.addEventListener("click", function () {
        var key = button.dataset.railGroup;
        var collapsed = railPrefs().collapsed.slice();
        var at = collapsed.indexOf(key);
        if (at === -1) collapsed.push(key); else collapsed.splice(at, 1);
        saveRailPrefs({ collapsed: collapsed });
      });
    });
    function railMenu(event, items) {
      var prefsNow = railPrefs();
      openContextMenu(event, items.concat([
        { label: "Show hidden pages", disabled: prefsNow.hidden.length === 0, run: function () { saveRailPrefs({ hidden: [] }); } },
        { label: "Reset order", hint: "all", run: function () { saveRailPrefs({ pinned: "", hidden: [], collapsed: [] }); } }
      ]));
    }
    rail.querySelectorAll(".rail-item").forEach(function (button) {
      button.addEventListener("contextmenu", function (event) {
        var id = button.dataset.route;
        var prefsNow = railPrefs();
        railMenu(event, [
          { label: prefsNow.pinned === id ? "Unpin" : "Pin to top", run: function () { saveRailPrefs({ pinned: prefsNow.pinned === id ? "" : id }); } },
          { label: "Hide", run: function () { saveRailPrefs({ hidden: prefsNow.hidden.concat([id]) }); } }
        ]);
      });
    });
    rail.querySelectorAll(".rail-group").forEach(function (button) {
      button.addEventListener("contextmenu", function (event) { railMenu(event, []); });
    });
  }

  function bootTitleTools() {
    document.addEventListener("click", function (event) {
      var tool = event.target.closest("[data-title-act]");
      if (!tool) return;
      if (tool.dataset.titleAct === "dictate") hubInvoke("show_island", { listen: false }).catch(reportError);
      else location.hash = "#/notes";
    });
  }

  var onboardingChecked = false;

  function needsWelcome() {
    return Promise.allSettled([hubLoadSettings(true), hubLoadModels(true), api("/history?limit=1")]).then(function (results) {
      var settings = results[0].status === "fulfilled" ? results[0].value : null;
      var models = results[1].status === "fulfilled" ? results[1].value : null;
      var history = results[2].status === "fulfilled" ? results[2].value : null;
      if (!settings || settings.onboarding_done) return false;
      if (models && models.dictation_ready) return false;
      if (Array.isArray(history) && history.length) return false;
      return true;
    });
  }

  function hubRoute() {
    var raw = String(location.hash || "#/home").replace(/^#\/?/, "");
    var parts = raw.split("/");
    var route = parts[0] || "home";
    if (route === "settings" && parts[1] === "dictate") route = "dictate";
    if (!PAGES[route]) route = "home";
    if (route !== "welcome" && !onboardingChecked) {
      onboardingChecked = true;
      needsWelcome().then(function (welcome) {
        if (welcome && hub.route !== "welcome") location.hash = "#/welcome";
      }).catch(function () {});
    }
    clearHubTimers();
    hub.route = route;
    document.documentElement.classList.toggle("onboarding", route === "welcome");
    renderRail();
    var page = document.getElementById("page");
    if (page) {
      page.dataset.view = route;
      // A page can set direct handlers on the container. Clear them so the
      // clicks of the last page do not run on the next one.
      page.onclick = null;
      page.oncontextmenu = null;
      page.onchange = null;
      page.oninput = null;
      page.innerHTML = '<div class="loading" aria-label="Loading"><div class="skeleton short"></div><div class="skeleton title"></div><div class="skeleton"></div></div>';
      page.scrollTop = 0;
    }
    PAGES[route]().catch(function (error) {
      if (!page) return;
      page.innerHTML = errorCard(error);
      var retry = page.querySelector("[data-retry-route]");
      if (retry) retry.addEventListener("click", hubRoute);
    });
  }

  function hubTitlebar() {
    document.addEventListener("click", function (event) {
      var button = event.target.closest("[data-act]");
      if (!button) return;
      var act = button.dataset.act;
      if (["tb-min", "tb-max", "tb-close"].indexOf(act) === -1) return;
      var win = window.__TAURI__ && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow
        ? window.__TAURI__.window.getCurrentWindow()
        : window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.getCurrentWindow
          ? window.__TAURI_INTERNALS__.getCurrentWindow
          : null;
      if (!win) return;
      if (act === "tb-min") win.minimize();
      if (act === "tb-max") win.toggleMaximize();
      if (act === "tb-close") win.close();
    });
  }

  function hubWarmWriter() {
    api("/settings", { fresh: true }).then(function (prefs) {
      if (prefs && prefs.writer) return api("/write/prepare", { method: "POST" });
    }).catch(function () {});
  }

  function hubRefreshHome() {
    if (hub.route !== "home" || !hub.settings) return;
    hubLoadSettings(true).then(function (settings) {
      var node = document.querySelector("[data-home-language]");
      if (node) node.textContent = hubLanguageName((settings && settings.from) || "");
    }).catch(function () {});
  }

  function companionUiSync(prefs) {
    var toggle = document.querySelector("[data-dot-toggle]");
    if (toggle) toggle.textContent = prefs.on ? "Hide Dot" : "Show Dot";
    var homeNote = document.querySelector('[data-home-note="murmur"]');
    if (homeNote) homeNote.hidden = !prefs.on;
    var pick = document.querySelector(".companion-pick");
    if (pick) pick.classList.toggle("is-paused", !prefs.on);
    var pickState = document.querySelector(".pick-state");
    if (pickState) pickState.innerHTML = '<span class="pick-led" aria-hidden="true"></span>' + (prefs.on ? "Active" : "Hidden");
    if (hub.route === "companion" && typeof companionPaintState === "function") {
      var page = document.getElementById("page");
      if (page) companionPaintState(page, prefs);
    }
  }

  window.dictateCompanionSync = function (on) {
    companionUiSync(companionPrefsSave(Object.assign(companionPrefs(), { on: Boolean(on) })));
  };

  window.addEventListener("hashchange", hubRoute);
  window.addEventListener("resize", function () {
    var rail = document.getElementById("rail");
    if (rail) railMarkerPlace(rail);
  });
  document.addEventListener("DOMContentLoaded", function () {
    hubTitlebar();
    bootTitleTools();
    bootTonePicker();
    bootCommands();
    bindUpdateControls();
    companionPrefsSave(Object.assign(companionPrefs(), { on: false }));
    hubInvoke("companion_visible").then(function (visible) {
      if (visible) window.dictateCompanionSync(true);
      else hubInvoke("hide_companion").catch(function () {});
    }).catch(function () {});
    window.addEventListener("storage", function (event) {
      if (event.key === "murmur.companion") companionUiSync(companionPrefs());
    });
    window.addEventListener("focus", hubRefreshHome);
    document.addEventListener("visibilitychange", function () { if (!document.hidden) hubRefreshHome(); });
    hubRoute();
    hubCheckUpdate(false);
    hubWatchTips();
    setTimeout(hubWarmWriter, 900);
  });
