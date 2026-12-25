  var homePerf = null;

  function homeSlowHtml() {
    var stt = homePerf && homePerf.stt_ms, ttft = homePerf && homePerf.llm_ttft_ms;
    var slowStt = Boolean(stt && stt.count && Number(stt.p50 || 0) >= 3000), slowAi = Boolean(ttft && ttft.count && Number(ttft.p50 || 0) >= 3000);
    if (!slowStt && !slowAi) return "";
    var ms = slowStt ? Number(stt.p50) : Number(ttft.p50);
    var line = slowStt ? "Orders take about " + esc((ms / 1000).toFixed(1)) + " s to become text here. A smaller speech model answers faster." : "The first word from the AI takes about " + esc((ms / 1000).toFixed(1)) + " s here. A smaller local model starts faster.";
    var href = slowStt ? "#/dictate" : "#/writer", label = slowStt ? "Open Dictation" : "Open AI Writer";
    return '<div class="strip-banner" aria-label="Slow on this PC"><span class="dot is-off" aria-hidden="true"></span><div><strong>Slow on this PC</strong> <span>' + line + '</span> <a class="link" href="' + href + '">' + label + "</a></div></div>";
  }

  async function bootHome() {
    var page = document.getElementById("page");
    var results = await Promise.allSettled([
      hubLoadSettings(true),
      hubLoadModels(true),
      hubLoadWriter(true),
      api("/history?limit=6").then(function (items) { hub.history = items || []; }),
      api("/notes").then(function (value) { hub.notes = value || { notes: [] }; }),
      api("/health/perf").then(function (perf) { homePerf = perf || null; }).catch(function () {})
    ]);
    var failed = results.filter(function (row) { return row.status === "rejected"; })[0];
    if (failed && !hub.settings) throw failed.reason;
    paintHome(page);
  }

  function paintHome(page) {
    page.innerHTML = renderHome();
    bindHome(page);
  }

  function recentRow(entry, index) {
    var id = entry.id || "";
    var meta = [latencyLabel(entry.latency_ms), timeAgo(entry.at)].filter(Boolean).join(" · ");
    return (
      '<div class="recent-row" data-recent="' + esc(id) + '">' +
      '<span class="recent-index" aria-hidden="true">' + String((index || 0) + 1).padStart(2, "0") + "</span>" +
      '<div class="recent-main"><span class="recent-text">' + esc(entry.text || "") + "</span>" +
      '<span class="recent-meta">' + esc(meta) + "</span></div>" +
      '<span class="recent-acts"><button type="button" class="icon-btn" data-recent-copy="' + esc(entry.text || "") + '" aria-label="Copy dictation" title="Copy">' + icon("copy", 13) + "</button>" +
      '<button type="button" class="icon-btn' + (entry.favourite ? " is-on" : "") + '" data-recent-fav="' + esc(id) + '" data-fav="' + (entry.favourite ? "1" : "0") + '" aria-label="Star dictation" title="Star">' + icon("star", 13) + "</button></span></div>"
    );
  }

  function recentMenu(entry, page) {
    return [
      { label: "Copy", hint: "Ctrl C", run: function () { copyText(entry.text || ""); } },
      {
        label: entry.favourite ? "Unstar" : "Star",
        run: function () {
          api("/history/favourite", { method: "POST", body: JSON.stringify({ id: entry.id, value: !entry.favourite }) }).then(function (reply) {
            var item = reply && reply.item;
            if (item) hub.history = (hub.history || []).map(function (row) { return row.id === item.id ? item : row; });
            paintHome(page);
          }).catch(reportError);
        }
      },
      {
        label: "Send to Notes",
        run: function () {
          api("/notes", { method: "POST", body: JSON.stringify({ text: entry.text || "" }) }).then(function (reply) {
            if (reply && reply.notes) hub.notes = reply.notes;
            paintHome(page);
          }).catch(reportError);
        }
      },
      null,
      {
        label: "Delete",
        danger: true,
        run: function () {
          api("/history/delete", { method: "POST", body: JSON.stringify({ id: entry.id }) }).then(function () {
            hub.history = (hub.history || []).filter(function (row) { return row.id !== entry.id; });
            paintHome(page);
          }).catch(reportError);
        }
      }
    ];
  }

  function noteStats(note) {
    if (!note) return "0 lines · 0 words";
    var lines = noteLines(note.text);
    var words = noteWords(note.text);
    return lines + (lines === 1 ? " line" : " lines") + " · " + words + (words === 1 ? " word" : " words");
  }

  function homeLastNote() {
    var pinned = typeof pinnedNote === "function" ? pinnedNote() : null;
    return pinned || ((hub.notes && hub.notes.notes) || [])[0] || null;
  }

  function lastNoteHtml(note) {
    if (!note) return '<p class="empty scratch-empty">No notes yet. Write one below and press Enter.</p>';
    return '<p class="scratch-text">' + esc(note.text) + "</p>";
  }

  function friendlyStt() {
    var id = hub.settings && hub.settings.stt;
    var names = { parakeet: "Parakeet v3", "parakeet-v2": "Parakeet v2", whisper: "Whisper base", "whisper-tiny": "Whisper tiny", "whisper-small": "Whisper small" };
    return names[id] || hubActiveSttName();
  }

  function metaLine(settings) {
    var cleanupOn = settings.remove_fillers !== false || settings.apply_corrections !== false || Boolean(settings.style);
    var writerOn = Boolean(settings.writer);
    var writerReady = Boolean(hub.writer && hub.writer.ready);
    var writerLabel = writerOn ? (writerReady ? "AI Writer ready" : "AI Writer on") : "AI Writer off";
    return (
      '<button type="button" class="meta-link" data-go="dictate">' + esc(friendlyStt()) + "</button>" +
      '<span class="meta-sep" aria-hidden="true">·</span>' +
      '<button type="button" class="meta-link" data-go="dictate" data-home-language>' + esc(hubLanguageName(settings.from || "")) + "</button>" +
      '<span class="meta-sep" aria-hidden="true">·</span>' +
      '<button type="button" class="meta-link" data-go="post">Cleanup ' + (cleanupOn ? "on" : "off") + "</button>" +
      '<span class="meta-sep" aria-hidden="true">·</span>' +
      '<button type="button" class="meta-link" data-go="writer">' + esc(writerLabel) + "</button>"
    );
  }

  function homeMode(mode) {
    var hints = { paste: "Paste the words into the app. Fastest.", type: "Type the words into the app. Use this where paste is blocked." };
    return (
      '<div class="home-mode" role="group" aria-label="How words land in the app">' +
      [["paste", "Paste"], ["type", "Type"]].map(function (pair) {
        return '<button type="button" data-home-mode="' + pair[0] + '" title="' + hints[pair[0]] + '" aria-pressed="' + (mode === pair[0] ? "true" : "false") + '">' + pair[1] + "</button>";
      }).join("") + "</div>"
    );
  }

  var homeMurmurBusy = false, homeMurmurNote = "", homeMurmurBad = false;

  function homeMurmurState(settings) {
    var writer = hub.writer || {};
    var local = !writer.provider || writer.provider === "local";
    var rows = writer.models || [];
    var active = rows.filter(function (row) { return row.id === writer.active; })[0] || null;
    var installed = active ? Boolean(active.installed) : rows.some(function (row) { return row.installed; });
    return {
      known: Boolean(hub.writer),
      speech: Boolean((hub.models || {}).dictation_ready),
      local: local,
      localReady: installed && writer.runtime !== false,
      model: writer.model || "Murmur",
      provider: writer.provider_label || writer.provider || "",
      on: Boolean(settings.writer),
      acts: Boolean(settings.writer_actions),
      ready: Boolean(writer.ready),
      runtime: writer.runtime !== false,
      error: writer.error || ""
    };
  }

  function homeMurmurLink(title, body, href, label) {
    return '<section class="setup-card" aria-label="Set up Murmur"><div class="setup-main"><strong>' + esc(title) + '</strong><span>' + esc(body) + '</span></div><div class="setup-act"><a class="btn btn-sm btn-primary" href="' + href + '">' + esc(label) + "</a></div></section>";
  }

  function homeMurmurHtml(settings) {
    var s = homeMurmurState(settings);
    if (!s.known) return "";
    if (!s.speech) return homeMurmurLink("Install a voice model first", "Murmur hears you with the speech model used by Murmur. Open Dictation and download one.", "#/dictate", "Open Dictation");
    if (s.local && !s.localReady) return homeMurmurLink("Install an AI Writer model", (s.runtime ? "No local AI model is installed yet." : "The AI engine is not installed yet.") + " Open AI Writer and install one, or pick Ollama, an API key or a CLI.", "#/writer", "Open AI Writer");
    if (!s.local && !s.ready) return homeMurmurLink("Connect AI Writer & Murmur", (s.error || "The external engine is not ready.") + " Check the connection on the AI Writer page.", "#/writer", "Open AI Writer");
    return "";
  }

  async function homeWaitWriter() {
    var deadline = Date.now() + 100000;
    for (;;) {
      await hubLoadWriter(true);
      var state = hub.writer || {};
      if (state.ready) return;
      if (state.error) throw new Error(state.error);
      if (state.provider && state.provider !== "local") throw new Error("Murmur needs setup on the AI Writer page.");
      if (!state.loading && !state.runtime) throw new Error("The Murmur engine is not installed yet.");
      if (Date.now() > deadline) throw new Error("Murmur is still starting. Open the AI Writer page to see its status.");
      await new Promise(function (resolve) { setTimeout(resolve, 1200); });
      if (hub.route !== "home") return;
    }
  }

  async function homeStartMurmur(page) {
    if (homeMurmurBusy) return;
    homeMurmurBusy = true;
    homeMurmurNote = ""; homeMurmurBad = false;
    paintHome(page);
    try {
      if (!(hub.models || {}).dictation_ready) throw new Error("Install a voice model first. Open Dictation to download one.");
      if (!hub.settings || !hub.settings.writer) await saveSettings({ writer: true });
      await api("/write/prepare", { method: "POST" });
      await homeWaitWriter();
      if (hub.route === "home") {
        await companionSetOn(true);
        homeMurmurNote = "Murmur is at the top and listening.";
      }
    } catch (error) {
      homeMurmurBad = true;
      homeMurmurNote = (error && error.message) || "Murmur did not start. Open the Murmur page to check its status.";
    }
    homeMurmurBusy = false;
    if (hub.route === "home") paintHome(page);
  }

  function homeScreenConsentHtml(settings) {
    if (settings.screen_memory_consent) return "";
    return (
      '<section class="setup-card" aria-label="Screen memory consent"><div class="setup-main">' +
      "<strong>Let Murmur keep a short screen memory?</strong>" +
      "<span>Murmur can see the screen while it helps you. With screen memory on, it keeps the last 30 frames of the display in front in memory only, never on disk, and pauses while a password manager window is visible. In local mode screen data never leaves this PC.</span></div>" +
      '<div class="setup-act"><div class="actions-row"><button type="button" class="btn btn-sm btn-primary" id="screen-consent-on">Turn on</button>' +
      '<button type="button" class="btn btn-sm" id="screen-consent-off">Not now</button></div></div></section>'
    );
  }

  function homeSetupHtml(settings) {
    var models = hub.models || {};
    var voiceReady = Boolean(models.dictation_ready);
    var downloading = Boolean(models.installing) || hubModelRows("stt").some(function (row) { return row.download; });
    var murmur = homeMurmurState(settings);
    var murmurReady = Boolean(murmur.ready) || (murmur.local && murmur.localReady);
    if (voiceReady && murmurReady) return "";
    function item(ok, label, body, href, button) {
      return (
        '<li><span class="dot ' + (ok ? "is-ok" : "is-off") + '" aria-hidden="true"></span>' +
        "<span><strong>" + esc(label) + "</strong> " + esc(body) + "</span>" +
        (ok ? "" : '<a class="btn btn-sm" href="' + href + '">' + esc(button) + "</a>") +
        "</li>"
      );
    }
    var items =
      item(voiceReady, "Voice:", voiceReady ? "ready" : downloading ? "downloading, it finishes on its own" : "not installed yet", "#/dictate", "Open Dictation") +
      (murmur.known ? item(murmurReady, "AI Writer & Murmur:", murmurReady ? "ready" : "no model or key yet. Pick local, Ollama, API or CLI", "#/writer", "Open AI Writer") : "");
    return (
      '<section class="setup-card" aria-label="Setup status"><div class="setup-main"><strong>Almost there</strong>' +
      '<ul class="setup-list">' + items + "</ul></div></section>"
    );
  }

  function homeLaunchHtml(settings, ready, murmurGo) {
    var prefs = companionPrefs();
    var mode = settings.insert_mode === "type" ? "type" : "paste";
    var handsFree = settings.hands_free || "Ctrl+Alt+Shift+D";
    var note = homeMurmurBusy ? "Starting Murmur on this computer…" : homeMurmurNote && (homeMurmurBad || prefs.on) ? homeMurmurNote : "";
    var noteKind = homeMurmurBusy ? "" : homeMurmurBad ? " is-bad" : " is-ok";
    var murmurHint = murmurGo === "dictate" ? "Set up a voice model first. Click to open Dictation." : murmurGo === "writer" ? "Finish AI Writer setup first. Click to open AI Writer." : "Opens the dot and starts listening.";
    return (
      '<section class="home-hero home-launch" aria-label="Murmur console">' +
      '<div class="launch-grid">' +
      '<button type="button" class="launch-btn launch-dictate" id="start-dictating"' + (ready ? "" : ' data-go="dictate"') + '>' +
      '<span class="launch-mark" aria-hidden="true">' + icon("mic", 22) + '</span><span class="launch-title">Dictate</span>' +
      '<span class="launch-keys">' + keysHtml(settings.shortcut || "Ctrl+Alt+D") + '</span>' +
      '<span class="launch-hint">' + (ready ? "Click to open the bar. Hold the keys to talk." : "Set up a voice model to start.") + "</span></button>" +
      '<button type="button" class="launch-btn launch-murmur" id="open-murmur" data-home-murmur' + (murmurGo ? ' data-murmur-go="' + murmurGo + '"' : "") + (homeMurmurBusy ? " disabled" : "") + '>' +
      '<span class="launch-mark" aria-hidden="true">' + icon("blob", 22) + '</span><span class="launch-title">' + (homeMurmurBusy ? "Opening Murmur…" : "Open Murmur") + '</span>' +
      '<span class="launch-keys">' + keysHtml(settings.command || "Ctrl+Alt+M") + '</span>' +
      '<span class="launch-hint">' + esc(murmurHint) + "</span></button>" +
      '</div>' +
      '<div class="home-launch-foot">' + homeMode(mode) +
      '<span class="home-hold">Hands-free: ' + keysHtml(handsFree) + ' press once to start, again to stop.</span>' +
      '<div class="home-side"><button type="button" class="side-toggle" id="home-demo">Try the demo</button><button type="button" class="side-toggle" data-dot-toggle>' + (prefs.on ? "Hide Dot" : "Show Dot") + '</button><a class="side-link" href="#/companion">Dot settings</a></div></div>' +
      '<div id="home-demo-result"></div>' +
      (note ? '<p class="home-note' + noteKind + '" role="status"' + (!homeMurmurBusy && !homeMurmurBad ? ' data-home-note="murmur"' : "") + ">" + esc(note) + "</p>" : "") +
      '<div class="home-meta">' + metaLine(settings) + "</div>" +
      "</section>"
    );
  }

  function renderHome() {
    var settings = hub.settings || {};
    var history = hub.history || [];
    var ready = Boolean((hub.models || {}).dictation_ready);
    var murmur = homeMurmurState(settings);
    var murmurGo = !murmur.speech ? "dictate" : murmur.local ? (murmur.localReady || murmur.ready ? "" : "writer") : (murmur.ready ? "" : "writer");
    var shortcut = settings.shortcut || "Ctrl+Alt+D";
    var rows = history.length
      ? history.slice(0, 4).map(function (entry, index) { return recentRow(entry, index); }).join("")
      : '<p class="empty">No dictations yet. Press ' + esc(shortcut) + " in any app.</p>";
    var last = homeLastNote();
    return (
      '<div class="home">' +
      '<div class="update-slot" data-update-slot="home"></div>' +
      pageHead("Home", null, null) +
      homeSlowHtml() +
      homeScreenConsentHtml(settings) +
      homeSetupHtml(settings) +
      homeMurmurHtml(settings) +
      homeLaunchHtml(settings, ready, murmurGo) +
      homeStateHtml(settings) +
      '<div class="home-bottom">' +
      '<section class="home-recent" aria-label="Recent dictations"><div class="home-sub-head"><div class="sub-title"><span class="micro">Activity</span><h2>Recent</h2></div><a class="link" href="#/history">All dictations</a></div>' +
      '<div class="recent-list" id="home-recent">' + rows + "</div></section>" +
      '<section class="scratch-card" aria-label="Scratchpad">' +
      '<div class="scratch-head"><div class="scratch-title-wrap"><span class="micro">Notes</span><div class="scratch-title-line"><h2>Quick note</h2><span class="scratch-meta" id="scratch-meta">' + esc(noteStats(last)) + '</span></div></div><a class="link" href="#/notes">Open notes</a></div>' +
      '<div class="scratch-preview" id="home-scratch-preview">' + lastNoteHtml(last) + "</div>" +
      '<form class="scratch-form" id="home-note-form"><span class="scratch-prompt" aria-hidden="true">&gt;</span>' +
      '<input id="home-note-input" type="text" placeholder="Write a note and press Enter" aria-label="Write a note" autocomplete="off" />' +
      '<button type="submit" class="scratch-add">Add</button></form></section>' +
      "</div></div>"
    );
  }

  function bindHome(page) {
    var start = page.querySelector("#start-dictating");
    if (start) start.addEventListener("click", function () {
      if (start.hasAttribute("data-go")) { location.hash = "#/dictate"; return; }
      hubInvoke("show_island", { listen: false }).catch(reportError);
    });
    var murmurOn = page.querySelector("[data-home-murmur]");
    if (murmurOn) murmurOn.addEventListener("click", function () {
      if (murmurOn.dataset.murmurGo) { location.hash = "#/" + murmurOn.dataset.murmurGo; return; }
      homeStartMurmur(page);
    });
    var demo = page.querySelector("#home-demo");
    if (demo) demo.addEventListener("click", async function () {
      var box = page.querySelector("#home-demo-result");
      demo.disabled = true;
      demo.textContent = "Running the demo…";
      try {
        var answer = await api("/demo", { method: "POST", body: JSON.stringify({}) });
        if (box) box.innerHTML = '<p class="home-note">' + esc(answer.text || "Demo finished.") + "</p>";
      } catch (error) { reportError(error); }
      demo.disabled = false;
      demo.textContent = "Try the demo";
    });
    var toggleDot = page.querySelector("[data-dot-toggle]");
    if (toggleDot) toggleDot.addEventListener("click", function () {
      companionSetOn(!companionPrefs().on);
      paintHome(page);
    });
    var consentOn = page.querySelector("#screen-consent-on");
    if (consentOn) consentOn.addEventListener("click", async function () {
      try {
        await saveSettings({ screen_memory: true });
        paintHome(page);
      } catch (error) { reportError(error); }
    });
    var consentOff = page.querySelector("#screen-consent-off");
    if (consentOff) consentOff.addEventListener("click", async function () {
      try {
        await saveSettings({ screen_memory: false });
        paintHome(page);
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-go]", function (button) { location.hash = "#/" + button.dataset.go; });
    bindChoice(page, "[data-home-mode]", async function (button) {
      await saveSettings({ insert_mode: button.dataset.homeMode });
      paintHome(page);
    });
    var list = page.querySelector("#home-recent");
    if (list) {
      list.addEventListener("click", async function (event) {
        var star = event.target.closest("[data-recent-fav]");
        if (star) {
          try {
            var value = star.dataset.fav !== "1";
            var reply = await api("/history/favourite", { method: "POST", body: JSON.stringify({ id: star.dataset.recentFav, value: value }) });
            var item = reply && reply.item;
            if (item) hub.history = (hub.history || []).map(function (entry) { return entry.id === item.id ? item : entry; });
            paintHome(page);
          } catch (error) { reportError(error); }
          return;
        }
        var copy = event.target.closest("[data-recent-copy]");
        if (copy) copyText(copy.dataset.recentCopy);
      });
      list.addEventListener("contextmenu", function (event) {
        var row = event.target.closest("[data-recent]");
        if (!row) return;
        var entry = (hub.history || []).filter(function (item) { return item.id === row.dataset.recent; })[0];
        if (entry) openContextMenu(event, recentMenu(entry, page));
      });
    }
    var form = page.querySelector("#home-note-form");
    var input = page.querySelector("#home-note-input");
    if (form && input) {
      form.addEventListener("submit", async function (event) {
        event.preventDefault();
        var text = input.value.trim();
        if (!text) return;
        try {
          var reply = await api("/notes", { method: "POST", body: JSON.stringify({ text: text }) });
          hub.notes = reply && reply.notes && Array.isArray(reply.notes.notes) ? reply.notes : { notes: [] };
          input.value = "";
          paintHome(page);
        } catch (error) { reportError(error); }
      });
    }
    renderUpdateSlots();
  }
