  function writerSubHtml(title, note, body) {
    return '<div class="writer-sub"><div class="writer-sub-head"><h3>' + esc(title) + "</h3>" +
      (note ? "<p>" + esc(note) + "</p>" : "") + "</div>" + body + "</div>";
  }

  function writerCardHtml(id, step, title, note, body) {
    return '<section class="writer-card" id="' + esc(id) + '" tabindex="-1" aria-labelledby="' + esc(id) + '-title">' +
      '<header class="writer-card-head"><span class="writer-card-step" aria-hidden="true">' + esc(step) + '</span>' +
      '<div class="writer-card-title"><h2 id="' + esc(id) + '-title">' + esc(title) + "</h2>" +
      (note ? "<p>" + esc(note) + "</p>" : "") + "</div></header>" +
      '<div class="writer-card-body">' + body + "</div></section>";
  }

  function writerJumpHtml() {
    var links = [
      ["writer-card-ai", "Writing AI"],
      ["writer-card-vision", "Screen vision"],
      ["writer-card-behaviour", "Murmur"],
      ["writer-card-screen", "Screen & pointer"],
      ["writer-card-replies", "Replies & notes"],
      ["writer-card-reminders", "Reminders"],
      ["writer-card-activity", "Recent actions"]
    ];
    return '<nav class="writer-jump" aria-label="AI Writer sections">' +
      links.map(function (row) {
        return '<button type="button" data-writer-jump="' + row[0] + '">' + esc(row[1]) + "</button>";
      }).join("") + "</nav>";
  }

  function writerRoleCardsHtml(settings, state) {
    var status = writerStatus(settings, state);
    var writerName = state.model || hubActiveWriterName();
    var writerWhere = status.external ? (state.provider_label || state.provider) : "Local · this computer";
    var writerBadge = status.needsKey ? "Needs a key"
      : status.needsModel ? "Needs a model"
      : status.bad ? "Needs attention"
      : state.loading ? "Starting…"
      : state.ready && status.on ? (status.external ? "Connected" : "Running now")
      : state.ready ? "Turned off"
      : "Not started";
    var writerTone = status.bad ? "bad" : state.ready && status.on ? "free" : "muted";
    var writerText = status.external
      ? "Writes your words and acts in apps. Uses " + (state.provider_label || state.provider) + "; requests go to that provider."
      : "Writes your words and acts in apps. Runs on this computer and stays offline.";

    var vision = hub.vision || {};
    var rows = vision.profiles || [];
    var selected = rows.filter(function (row) { return row.id === vision.selected; })[0] || null;
    var running = Boolean(selected && vision.ready && vision.active === selected.id);
    var visionMode = settings.writer_vision === "on" ? "on" : settings.writer_vision === "off" ? "off" : "auto";
    var visionBadge = visionMode === "off" ? "Turned off"
      : !selected ? "Not installed"
      : running ? "Running now"
      : vision.loading ? "Starting…"
      : "Used on demand";
    var visionTone = visionMode === "off" || !selected ? "muted" : running ? "free" : "rec";
    var visionText = visionMode === "off"
      ? "Off. Murmur reads screen text with Windows only and starts no vision model."
      : selected
        ? "A separate helper that only reads screenshots and images for Murmur. It never writes or acts. " +
          (running ? "It is running now." : "It starts only when needed.")
        : "No local helper yet. Murmur uses your writing AI's own vision when it has one, or Windows screen text reading.";

    return '<article class="writer-role is-primary" aria-label="Writing AI">' +
      '<div class="writer-role-head"><span class="writer-role-mark" aria-hidden="true">' + icon("pen", 16) + '</span>' +
      '<div class="writer-role-main"><span class="writer-role-kicker">Writes &amp; acts</span><strong>' + esc(writerName) + "</strong><span>" + esc(writerWhere) + "</span></div>" +
      hubBadge(writerBadge, writerTone) + "</div>" +
      "<p>" + esc(writerText) + "</p>" +
      '<button type="button" class="btn btn-sm" data-writer-jump="writer-card-ai">Writing AI settings</button></article>' +
      '<article class="writer-role" aria-label="Screen vision helper">' +
      '<div class="writer-role-head"><span class="writer-role-mark" aria-hidden="true">' + icon("search", 16) + '</span>' +
      '<div class="writer-role-main"><span class="writer-role-kicker">Looks at screens · helper</span><strong>' + esc(selected ? selected.name : "No local helper") + "</strong><span>" + esc(selected ? "Installed on this computer" : "Not installed") + "</span></div>" +
      hubBadge(visionBadge, visionTone) + "</div>" +
      "<p>" + esc(visionText) + "</p>" +
      '<button type="button" class="btn btn-sm" data-writer-jump="writer-card-vision">Screen vision settings</button></article>';
  }

  function writerSpeedNote() {
    var ttft = hub.perf && hub.perf.llm_ttft_ms;
    var ms = ttft && Number(ttft.p50 || 0);
    if (!ttft || !ttft.count || ms < 3000) return "";
    return '<div class="strip-banner" aria-label="Slow writing model"><span class="dot is-off" aria-hidden="true"></span><div><strong>Slow on this PC</strong> <span>The first word takes about ' + esc((ms / 1000).toFixed(1)) + ' s here (median of the last ' + esc(ttft.count) + ' replies). A smaller local model starts faster.</span></div></div>';
  }

  function writerOverviewHtml(settings, state) {
    return '<div class="writer-overview">' + writerBannerHtml(settings, state) +
      writerSpeedNote() +
      '<p class="writer-role-intro">Two different jobs: Writing AI writes your text and does tasks. Screen vision only helps Murmur see pictures and the screen.</p>' +
      '<div class="writer-roles" aria-label="Which AI does what">' + writerRoleCardsHtml(settings, state) + "</div>" +
      writerJumpHtml() + "</div>";
  }

  function writerBindJumps(page) {
    page.querySelectorAll("[data-writer-jump]").forEach(function (button) {
      button.addEventListener("click", function () {
        var target = page.querySelector("#" + button.dataset.writerJump);
        if (!target) return;
        target.scrollIntoView({ block: "start" });
        if (target.focus) target.focus({ preventScroll: true });
      });
    });
  }
