  var hubUpdateTimer = 0;
  var hubUpdateBusy = false;
  var hubUpdateDismissed = false;

  function hubUpdateInfo() {
    var info = hub.update;
    return info && info.available && info.build ? info : null;
  }

  function hubUpdatePlainNotes(raw) {
    return String(raw || "")
      .replace(/\r/g, "")
      .split("\n")
      .map(function (line) {
        return line
          .replace(/^\s*[-*+]\s+/, "• ")
          .replace(/^\s*#{1,6}\s*/, "")
          .replace(/\*\*([^*]+)\*\*/g, "$1")
          .replace(/`([^`]+)`/g, "$1")
          .trim();
      })
      .filter(Boolean)
      .join("\n");
  }

  function hubUpdatePhaseLabel(state) {
    var version = state.version ? " " + state.version : "";
    if (state.phase === "downloading") return "Downloading version" + version + "… " + Math.max(0, Math.min(100, Number(state.percent || 0))) + "%";
    if (state.phase === "checking") return "Checking the download…";
    if (state.phase === "unpacking") return "Unpacking the update…";
    if (state.phase === "restarting") return "Restarting Murmur…";
    if (state.phase === "ready") return "Version" + version + " is ready. Restart Murmur to finish.";
    return "Preparing the update…";
  }

  function hubUpdateBoxHtml(info, settings) {
    var state = hub.updateProgress || null;
    var phase = state && state.phase ? state.phase : "";
    var running = Boolean(phase === "downloading" || phase === "checking" || phase === "unpacking" || phase === "restarting");
    var ready = phase === "ready";
    var failed = phase === "error";
    var notes = hubUpdatePlainNotes(info.release_notes);
    var progress = "";
    if (running) progress = hubUpdatePhaseLabel(state);
    else if (ready) progress = hubUpdatePhaseLabel(state);
    else if (failed) progress = "The update did not finish. Try again later.";
    var button = phase === "restarting" ? "" : ready
      ? '<button type="button" class="btn btn-primary" data-update-restart>Restart Murmur</button>'
      : '<button type="button" class="btn btn-primary" data-update-install' + (running ? " disabled" : "") + ">Update now</button>";
    return (
      '<section class="update-banner' + (settings ? " update-settings" : "") + '" aria-label="Murmur update">' +
      '<div class="update-copy"><span class="mini-label">Update</span><strong class="update-title">Version ' + esc(info.latest) + " is available</strong>" +
      '<p class="muted update-sub">Murmur ' + esc(info.current || "") + " is installed. You choose when to install.</p>" +
      '<div class="update-notes">' + esc(notes || "No release notes were attached to this release.") + "</div>" +
      '<p class="update-progress" role="status" aria-live="polite"' + (progress ? "" : " hidden") + ">" + esc(progress) + "</p>" +
      "</div>" +
      '<div class="update-actions">' + button +
      (!settings && !running && !ready ? '<button type="button" class="btn btn-ghost" data-update-later>Later</button>' : "") +
      "</div></section>"
    );
  }

  function hubWhatsNewInfo() {
    var info = hub.update;
    return info && info.unseen && !info.available ? info : null;
  }

  function hubWhatsNewHtml(info, settings) {
    var notes = hubUpdatePlainNotes(info.release_notes);
    return (
      '<section class="update-banner update-whatsnew' + (settings ? " update-settings" : "") + '" aria-label="What is new in Murmur">' +
      '<div class="update-copy"><span class="mini-label">What\'s new</span><strong class="update-title">Murmur ' + esc(info.current || info.latest || "") + " is installed</strong>" +
      '<p class="muted update-sub">These are the notes from this release.</p>' +
      '<div class="update-notes">' + esc(notes || "No release notes were attached to this release.") + "</div></div>" +
      '<div class="update-actions"><button type="button" class="btn btn-ghost" data-whats-new-dismiss>Close</button></div></section>'
    );
  }

  function renderUpdateSlots() {
    document.querySelectorAll("[data-update-slot]").forEach(function (slot) {
      var info = hubUpdateInfo();
      var settings = slot.dataset.updateSlot === "settings";
      if (info && (settings || !hubUpdateDismissed)) {
        slot.innerHTML = hubUpdateBoxHtml(info, settings);
        return;
      }
      var whatsNew = hubWhatsNewInfo();
      if (whatsNew) {
        slot.innerHTML = hubWhatsNewHtml(whatsNew, settings);
        return;
      }
      slot.innerHTML = "";
    });
  }

  async function hubWhatsNewDismiss() {
    var info = hub.update;
    if (!info) return;
    info.unseen = false;
    try {
      await api("/update/seen", { method: "POST" });
    } catch (error) {
      void error;
    }
    renderUpdateSlots();
  }

  async function hubCheckUpdate(manual) {
    var note = document.getElementById("settings-update-note");
    if (manual && note) note.textContent = "Checking…";
    try {
      var info = await api("/update", { fresh: true });
      hub.update = info;
      if (manual && note) {
        if (info && info.available && info.build) note.textContent = "Version " + info.latest + " is available.";
        else if (info && info.available) note.textContent = "Version " + info.latest + " is out, but there is no installer for this computer yet.";
        else note.textContent = "Murmur is up to date.";
      }
    } catch (error) {
      hub.update = null;
      if (manual && note) note.textContent = "Could not check for updates right now. Try again later.";
    }
    renderUpdateSlots();
  }

  async function hubUpdateStart() {
    var info = hubUpdateInfo();
    if (!info || hubUpdateBusy) return;
    hubUpdateBusy = true;
    hub.updateProgress = { running: true, phase: "downloading", percent: 0, version: info.latest };
    renderUpdateSlots();
    try {
      await api("/update", { method: "POST" });
      hubUpdatePoll();
    } catch (error) {
      hubUpdateBusy = false;
      hub.updateProgress = { running: false, phase: "error", version: info.latest };
      renderUpdateSlots();
    }
  }

  function hubUpdatePoll() {
    clearTimeout(hubUpdateTimer);
    hubUpdateTimer = setTimeout(async function () {
      try {
        var state = await api("/update/progress", { fresh: true });
        hub.updateProgress = state;
        if (state.running) {
          renderUpdateSlots();
          hubUpdatePoll();
          return;
        }
        hubUpdateBusy = false;
        if (state.phase !== "ready" && state.phase !== "error") {
          hub.updateProgress = { running: false, phase: "error", version: state.version };
        }
        renderUpdateSlots();
      } catch (error) {
        hubUpdateBusy = false;
        hub.updateProgress = { running: false, phase: "error" };
        renderUpdateSlots();
      }
    }, 600);
  }

  async function hubUpdateRestart() {
    var info = hubUpdateInfo();
    if (!info || hubUpdateBusy) return;
    hubUpdateBusy = true;
    hub.updateProgress = { running: true, phase: "restarting", version: info.latest, percent: 100 };
    renderUpdateSlots();
    try {
      await api("/update/restart", { method: "POST" });
    } catch (error) {
      hubUpdateBusy = false;
      hub.updateProgress = { running: false, phase: "error", version: info.latest };
      renderUpdateSlots();
    }
  }

  async function hubUpdateRollback() {
    var note = document.getElementById("settings-update-note");
    if (note) note.textContent = "Restoring the previous version…";
    try {
      await api("/update/rollback", { method: "POST" });
      if (note) note.textContent = "Restoring… Murmur restarts in a moment.";
    } catch (error) {
      if (note) note.textContent = (error && error.message) || "There is no previous version to restore.";
    }
  }

  function bindUpdateControls() {
    document.addEventListener("click", function (event) {
      var dismiss = event.target.closest("[data-whats-new-dismiss]");
      if (dismiss && !dismiss.disabled) {
        hubWhatsNewDismiss();
        return;
      }
      var button = event.target.closest("[data-update-install], [data-update-restart], [data-update-later]");
      if (!button || button.disabled) return;
      if (button.hasAttribute("data-update-later")) {
        hubUpdateDismissed = true;
        renderUpdateSlots();
        return;
      }
      if (button.hasAttribute("data-update-restart")) hubUpdateRestart();
      else hubUpdateStart();
    });
  }
