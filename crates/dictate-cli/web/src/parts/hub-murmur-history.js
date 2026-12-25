  var murmurHistory = [], murmurHistoryOpen = "";

  function murmurRunningView(state) {
    var step = state.phase === "acting" ? "Acting" : state.phase === "generating" ? "Planning" : "Working";
    var line = state.detail || (state.goal ? (step === "Acting" ? "Doing: " : step === "Planning" ? "Planning: " : "On it: ") + state.goal : step === "Acting" ? "Doing the next step." : "Planning the next step.");
    return { tone: "is-live", label: step, line: line };
  }

  function murmurRetry(page, request) {
    var text = String(request || "").trim();
    if (!text) return;
    murmurAskSend(page, text);
  }

  function murmurHeardHtml(state) {
    var speech = state && state.speech;
    if (!speech || !speech.text) return "";
    var label = speech.kind === "rule" ? "Rule" : speech.kind === "command" ? "Command" : "Hearing";
    return '<p class="murmur-heard" role="status">' + esc(label) + ": \u201c" + esc(speech.text) + "\u201d</p>";
  }

  function murmurReplaceOrder(text) {
    var folded = String(text || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9\s]/g, " ").replace(/\s+/g, " ").trim();
    var words = folded.split(" ").filter(Boolean);
    if (words.length < 3 || !/^(stop|halt|detente|stopp|ferma)$/.test(words[0]) || words[1] === "listening") return "";
    return words.slice(1).join(" ");
  }

  async function murmurSteer(page, order) {
    var answer = await api("/reflex", { method: "POST", body: JSON.stringify({ text: order, commit: true }) }).catch(function (error) {
      return error && error.status === 409 ? { action: "blocked", error: error.message } : null;
    });
    if (!answer || answer.action === "none" || !answer.action) return false;
    if (answer.action === "blocked") murmurTurn = { state: "error", text: answer.error || "Murmur refused that order." };
    else if (answer.action === "pause") murmurTurn = { state: "paused", text: "Paused. Read the task below, add a rule or press Continue." };
    else if (answer.action === "stop") murmurTurn = { state: "info", text: "Stopped." };
    else if (answer.action === "rule") murmurTurn = { state: "info", text: answer.added === false ? "Rule already saved." : "Rule added. Murmur continues with it." };
    else if (answer.action === "resume") murmurTurn = { state: "info", text: "Continuing." };
    else murmurTurn = { state: "info", text: answer.text || "Done." };
    if (hub.route === "companion" && page.isConnected) { murmurPaintReply(page); murmurRefreshState(page); }
    return true;
  }

  function murmurStepTime(step) {
    if (!step || step.seconds == null) return "";
    return ' <span class="murmur-elapsed">' + (step.seconds < 1 ? "&lt;1 s" : esc(step.seconds) + " s") + "</span>";
  }

  function murmurHistoryKey(task) {
    return String(task.started_at || 0) + ":" + String(task.finished_at || 0);
  }

  function murmurHistoryDuration(task) {
    if (!task || !task.started_at || !task.finished_at || task.finished_at < task.started_at) return "";
    var seconds = task.finished_at - task.started_at;
    return seconds < 60 ? seconds + " s" : murmurTime(seconds);
  }

  function murmurHistoryMeta(task) {
    var duration = murmurHistoryDuration(task);
    var count = (task.steps || []).length;
    var ended = task.status === "stopped" ? "Stopped" : task.status === "paused" ? "Paused" : "";
    return (ended ? ended + " · " : "") + timeAgo(task.finished_at || task.started_at) + (duration ? " · " + duration : "") + (count ? " · " + count + (count === 1 ? " step" : " steps") : "");
  }

  function murmurHistoryDetail(task) {
    var steps = task.steps || [], logs = task.action_log || [], rules = task.session_rules || [];
    return (
      '<div class="murmur-log">' +
      (steps.length ? '<ol class="murmur-steps">' + steps.map(function (step) {
        return '<li class="is-' + esc(step.status) + '">' + murmurGlyph(step.status) + "<span>" + esc(step.text) + murmurStepTime(step) + "</span></li>";
      }).join("") + "</ol>" : "") +
      (rules.length ? '<div class="murmur-rules"><span class="micro">Rules</span>' + rules.map(function (rule) { return "<span>" + esc(rule.text) + "</span>"; }).join("") + "</div>" : "") +
      (task.checkpoint && task.checkpoint.note && task.checkpoint.note !== "Completed." ? '<div class="murmur-rules"><span class="micro">Why it ended</span><span>' + esc(task.checkpoint.note) + "</span></div>" : "") +
      (logs.length ? '<span class="micro">Actions</span>' + logs.slice(-12).map(function (log) {
        return '<div class="murmur-log-row"><span class="murmur-log-act mono">' + esc(log.action) + "</span><span>" + esc(log.target) + (log.target && log.result ? " · " : "") + "<em>" + esc(log.result) + "</em></span></div>";
      }).join("") : "") +
      '<div class="murmur-reply-actions"><button type="button" class="btn btn-sm" data-murmur-action="history-again" data-id="' + esc(murmurHistoryKey(task)) + '">Ask again</button></div>' +
      "</div>"
    );
  }

  function murmurHistoryHtml() {
    var tasks = murmurHistory || [];
    var rows = tasks.slice(0, 8).map(function (task) {
      var id = murmurHistoryKey(task);
      var open = murmurHistoryOpen === id;
      var ok = task.status === "completed";
      return (
        '<li class="murmur-act-row' + (ok ? "" : " is-bad") + '">' + murmurGlyph(ok ? "done" : "failed") +
        '<div class="murmur-act-main"><span class="murmur-act-name">' + esc(task.goal || "Task") + "</span><em>" + esc(murmurHistoryMeta(task)) + "</em></div>" +
        '<button type="button" class="btn btn-sm" data-murmur-action="history-open" data-id="' + esc(id) + '" aria-expanded="' + (open ? "true" : "false") + '">' + (open ? "Hide" : "Details") + "</button></li>" +
        (open ? "<li>" + murmurHistoryDetail(task) + "</li>" : "")
      );
    }).join("");
    return (
      '<section class="murmur-activity" aria-label="Task history">' +
      '<div class="murmur-task-head"><div class="murmur-task-title"><span class="micro">History</span><strong>Past tasks</strong></div>' +
      '<div class="murmur-task-side"><button type="button" class="icon-btn" data-murmur-action="refresh-history" aria-label="Refresh history" title="Refresh">' + icon("refresh", 12) + "</button></div></div>" +
      (rows ? '<ul class="murmur-acts">' + rows + "</ul>" : '<p class="empty">Nothing yet. Finished tasks show up here with their steps and times.</p>') +
      "</section>"
    );
  }

  function murmurHistoryLoad(page, session) {
    return api("/agent/history").then(function (reply) {
      if (session !== undefined && session !== murmurSession) return;
      if (hub.route !== "companion" || !page.isConnected) return;
      murmurHistory = (reply && reply.tasks) || [];
      murmurPaintLive(page);
    }).catch(function () {});
  }

  function murmurHistoryClick(action, button, page) {
    if (action === "history-open") {
      var id = button.dataset.id || "";
      murmurHistoryOpen = murmurHistoryOpen === id ? "" : id;
      murmurPaintLive(page);
      return true;
    }
    if (action === "history-again") {
      var wanted = button.dataset.id;
      var task = murmurHistory.find(function (entry) { return murmurHistoryKey(entry) === wanted; });
      var input = page.querySelector("#murmur-ask-input");
      if (task && input) {
        input.value = task.goal || "";
        input.focus();
      }
      return true;
    }
    if (action === "refresh-history") {
      murmurHistoryLoad(page);
      return true;
    }
    return false;
  }
