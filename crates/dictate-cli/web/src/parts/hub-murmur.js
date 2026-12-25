  var murmurState = null, murmurActivity = [], murmurCanUndo = false, murmurTurn = null, murmurAbort = null, murmurSession = 0, murmurLiveKey = "";

  function murmurTime(seconds) {
    var value = Math.max(0, Math.round(Number(seconds || 0)));
    return Math.floor(value / 60) + ":" + String(value % 60).padStart(2, "0");
  }

  function murmurElapsed(state) {
    if (!state || !state.started_at || state.status === "idle") return "";
    var end = state.finished_at || Math.floor(Date.now() / 1000);
    return end >= state.started_at ? murmurTime(end - state.started_at) : "";
  }

  function murmurTaskActive(state) {
    return Boolean(state && (state.busy || state.status === "running" || state.status === "paused"));
  }

  function murmurPolling() {
    return Boolean((murmurTurn && murmurTurn.state === "writing") || murmurTaskActive(murmurState));
  }

  function murmurPhase(state) {
    if (!state) return { tone: "is-off", label: "Checking…", line: "Reading what Murmur is doing." };
    if (state.paused || state.status === "paused") return { tone: "is-warn", label: "Waiting for you", line: state.confirm_in != null ? "Waiting for your ok. Expires in " + state.confirm_in + " s." : state.detail || (state.checkpoint && state.checkpoint.note) || "Read the task, add a rule or press Continue." };
    if (state.busy || state.status === "running") return murmurRunningView(state);
    if (state.status === "completed") return { tone: "is-ok", label: "Done", line: state.goal ? "Finished: " + state.goal : "The last task finished." };
    if (state.status === "stopped") return { tone: "is-off", label: "Stopped", line: state.goal ? "Stopped: " + state.goal : "The last task stopped." };
    var mode = hub.settings && hub.settings.agent_mode;
    var note = mode === "dry_run" ? " Dry run is on: Murmur plans and does nothing." : mode === "guide" ? " Guide mode is on: Murmur points only." : mode === "background" ? " Background mode: your pointer stays put." : "";
    return { tone: "is-off", label: "Ready", line: "Ask Murmur to do something in your apps, or hold the talk keys." + note };
  }

  function murmurConsoleHtml() {
    var settings = hub.settings || {};
    var command = settings.command || "Ctrl+Alt+M";
    return (
      '<section class="murmur-console" aria-label="Murmur console">' +
      '<div class="murmur-head"><div class="murmur-state"><span class="dot is-off" id="murmur-dot" aria-hidden="true"></span>' +
      '<div class="murmur-state-text" role="status" aria-live="polite"><strong id="murmur-state-label">Checking…</strong><span id="murmur-state-line">Reading what Murmur is doing.</span></div></div>' +
      '<button type="button" class="btn btn-sm btn-primary" id="murmur-talk">' + icon("mic", 13) + " Talk</button></div>" +
      '<form class="murmur-ask" id="murmur-ask-form">' +
      '<input class="input" id="murmur-ask-input" type="text" placeholder="Ask Murmur to do something" aria-label="Ask Murmur to do something" autocomplete="off" />' +
      '<button type="submit" class="btn btn-primary" id="murmur-ask-send">Ask</button></form>' +
      '<p class="murmur-hint">Hold ' + keysHtml(command) + ' to talk from any app. Talk shows the dot and starts listening. Short requests like “scroll down” need no model. Anything you did not name asks first.</p>' +
      '<div id="murmur-reply"></div>' +
      "</section>"
    );
  }

  function murmurReplyHtml() {
    var turn = murmurTurn;
    if (!turn) return "";
    var kind = turn.state;
    var writing = kind === "writing";
    var copyable = (kind === "answer" || kind === "info") && Boolean(turn.text);
    var title = writing ? "Working" : kind === "confirm" ? "Needs your ok" : kind === "error" ? "What happened" : kind === "paused" ? "Waiting for you" : kind === "info" ? "Murmur" : "Answer";
    var text = turn.text || (writing ? "Thinking…" : "");
    return (
      '<div class="murmur-reply is-' + esc(kind) + '" role="status">' +
      '<div class="murmur-reply-head"><span class="micro">' + esc(title) + "</span>" +
      (writing ? '<button type="button" class="btn btn-sm btn-ghost" data-murmur-action="stop">Stop</button>' : "") +
      '<button type="button" class="icon-btn" data-murmur-action="dismiss" aria-label="Dismiss answer" title="Dismiss">' + icon("close", 12) + "</button></div>" +
      (text ? '<p class="murmur-reply-text">' + esc(text) + "</p>" : "") +
      (turn.note ? '<p class="murmur-reply-note">' + esc(turn.note) + "</p>" : "") +
      (kind === "confirm" ? '<div class="murmur-reply-actions"><button type="button" class="btn btn-sm btn-primary" data-murmur-action="confirm">Confirm</button><button type="button" class="btn btn-sm" data-murmur-action="decline">Decline</button></div>' : "") +
      (kind === "paused" ? '<div class="murmur-reply-actions"><button type="button" class="btn btn-sm btn-primary" data-murmur-action="continue">Continue</button></div>' : "") +
      (kind === "error" && turn.request ? '<div class="murmur-reply-actions"><button type="button" class="btn btn-sm" data-murmur-action="retry">' + icon("refresh", 12) + " Try again</button></div>" : "") +
      (copyable ? '<div class="murmur-reply-actions"><button type="button" class="btn btn-sm" data-murmur-action="copy">' + icon("copy", 12) + ' Copy</button><button type="button" class="btn btn-sm" data-murmur-action="insert">Insert at cursor</button></div>' : "") +
      "</div>"
    );
  }

  function murmurGlyph(status) {
    if (status === "done") return '<span class="murmur-glyph is-done" aria-hidden="true">' + icon("check", 10) + "</span>";
    if (status === "failed") return '<span class="murmur-glyph is-failed" aria-hidden="true">' + icon("close", 10) + "</span>";
    return '<span class="murmur-glyph is-pending" aria-hidden="true"></span>';
  }

  function murmurTaskHtml() {
    var state = murmurState;
    if (!state || !state.goal) return "";
    var running = state.status === "running" || state.status === "paused";
    if (!running && state.status !== "completed" && state.status !== "stopped") return "";
    var paused = state.status === "paused";
    var steps = state.steps || [];
    var logs = (state.action_log || []).slice(-6);
    var rules = state.session_rules || [];
    var note = paused ? (state.confirm_in != null ? "Waiting for your ok. Expires in " + state.confirm_in + " s." : (state.checkpoint && state.checkpoint.note) || "") : "";
    return (
      '<section class="murmur-task" aria-label="' + (running ? "Current task" : "Last task") + '">' +
      '<div class="murmur-task-head"><div class="murmur-task-title"><span class="micro">' + (running ? "Now" : "Last task") + "</span><strong>" + esc(state.goal) + "</strong></div>" +
      '<div class="murmur-task-side"><span class="murmur-elapsed mono" id="murmur-elapsed">' + esc(murmurElapsed(state)) + "</span>" +
      (paused ? '<button type="button" class="btn btn-sm btn-primary" data-murmur-action="resume">' + icon("arrow", 12) + " Continue</button>" : "") +
      (murmurTaskActive(state) ? '<button type="button" class="btn btn-sm btn-ghost" data-murmur-action="stop">Stop</button>' : "") +
      "</div></div>" +
      (note ? '<p class="murmur-task-note">' + esc(note) + "</p>" : "") +
      murmurHeardHtml(state) +
      (steps.length ? '<ol class="murmur-steps">' + steps.map(function (step) { return '<li class="is-' + esc(step.status) + '">' + murmurGlyph(step.status) + "<span>" + esc(step.text) + murmurStepTime(step) + "</span></li>"; }).join("") + "</ol>" : "") +
      (logs.length ? '<div class="murmur-log"><span class="micro">Actions</span>' + logs.map(function (log) { return '<div class="murmur-log-row"><span class="murmur-log-act mono">' + esc(log.action) + "</span><span>" + esc(log.target) + "</span><em>" + esc(log.result) + "</em></div>"; }).join("") + "</div>" : "") +
      (rules.length ? '<div class="murmur-rules"><span class="micro">Rules for this task</span>' + rules.map(function (rule) { return "<span>" + esc(rule.text) + "</span>"; }).join("") + "</div>" : "") +
      (paused ? '<form class="murmur-rule-form" id="murmur-rule-form"><input class="input" id="murmur-rule-input" type="text" placeholder="Tell Murmur what to change, then it continues" aria-label="Rule for this task" autocomplete="off" /><button type="submit" class="btn btn-sm">Add and continue</button></form>' : "") +
      "</section>"
    );
  }

  function murmurActivityHtml() {
    var entries = murmurActivity || [];
    var rows = entries.slice(0, 8).map(function (entry) {
      return (
        '<li class="murmur-act-row' + (entry.ok ? "" : " is-bad") + '">' + murmurGlyph(entry.ok ? "done" : "failed") +
        '<div class="murmur-act-main"><span class="murmur-act-name">' + esc(entry.action) + (entry.target ? " · " + esc(entry.target) : "") + "</span>" +
        (entry.result ? '<em title="' + esc(entry.result) + '">' + esc(entry.result) + "</em>" : "") + "</div>" +
        '<span class="murmur-act-time mono">' + esc(timeAgo(entry.at)) + "</span></li>"
      );
    }).join("");
    return (
      '<section class="murmur-activity" aria-label="Recent actions">' +
      '<div class="murmur-task-head"><div class="murmur-task-title"><span class="micro">Activity</span><strong>Recent actions</strong></div>' +
      '<div class="murmur-task-side">' + (murmurCanUndo ? '<button type="button" class="btn btn-sm" data-murmur-action="undo">' + icon("refresh", 12) + " Undo last file change</button>" : "") +
      '<button type="button" class="icon-btn" data-murmur-action="refresh-activity" aria-label="Refresh actions" title="Refresh">' + icon("refresh", 12) + "</button></div></div>" +
      (rows ? '<ul class="murmur-acts">' + rows + "</ul>" : '<p class="empty">Nothing yet. Ask Murmur to do something above, or say “scroll down” in any app.</p>') +
      "</section>"
    );
  }

  function murmurLiveHtml() {
    return murmurTaskHtml() + murmurHistoryHtml() + murmurActivityHtml();
  }

  function murmurLiveKeyNow() {
    var state = murmurState || {};
    return JSON.stringify([state.goal, state.status, state.steps, state.action_log, state.session_rules, state.checkpoint, state.detail, state.phase, state.confirm_in, state.speech, murmurActivity, murmurCanUndo, murmurHistory.map(murmurHistoryKey), murmurHistoryOpen]);
  }

  function murmurConfirmNote(page, state) {
    if (!murmurTurn || murmurTurn.state !== "confirm") return;
    var note = state && state.confirm_in != null ? "Expires in " + state.confirm_in + " s. After that, nothing is done." : "";
    if ((murmurTurn.note || "") === note) return;
    murmurTurn.note = note;
    murmurPaintReply(page);
  }

  function murmurPaintHead(page) {
    murmurConfirmNote(page, murmurState);
    var view = murmurPhase(murmurState);
    var dot = page.querySelector("#murmur-dot");
    if (dot) dot.className = "dot " + view.tone;
    var label = page.querySelector("#murmur-state-label");
    if (label) label.textContent = view.label;
    var line = page.querySelector("#murmur-state-line");
    if (line) line.textContent = view.line;
    var visible = page.querySelector("#companion-visible-state");
    if (visible) visible.innerHTML = statusLine(companionPrefs(), murmurState);
  }

  function murmurPaintReply(page) {
    var box = page.querySelector("#murmur-reply");
    if (box) box.innerHTML = murmurReplyHtml();
  }

  function murmurPaintLive(page) {
    var box = page.querySelector("#murmur-live");
    if (!box) return;
    var key = murmurLiveKeyNow();
    if (key !== murmurLiveKey) {
      murmurLiveKey = key;
      box.innerHTML = murmurLiveHtml();
      var rule = page.querySelector("#murmur-rule-form");
      if (rule) rule.addEventListener("submit", function (event) { event.preventDefault(); murmurRule(page); });
    }
    var elapsed = page.querySelector("#murmur-elapsed");
    if (elapsed) elapsed.textContent = murmurElapsed(murmurState);
  }

  function murmurLoadActivity(page, session) {
    return api("/activity").then(function (reply) {
      if (session !== undefined && session !== murmurSession) return;
      if (hub.route !== "companion" || !page.isConnected) return;
      murmurActivity = (reply && reply.entries) || [];
      murmurCanUndo = Boolean(reply && reply.can_undo);
      murmurPaintLive(page);
    }).catch(function () {});
  }

  function murmurRefreshState(page) {
    api("/agent/state").then(function (state) {
      if (hub.route !== "companion" || !page.isConnected) return;
      murmurState = state || {};
      murmurPaintHead(page);
      murmurPaintLive(page);
    }).catch(function () {});
  }

  function murmurPoll(page, session) {
    if (session !== murmurSession || hub.route !== "companion" || !page.isConnected) return;
    api("/agent/state").then(function (state) {
      if (session !== murmurSession || hub.route !== "companion" || !page.isConnected) return;
      var wasActive = murmurTaskActive(murmurState);
      murmurState = state || {};
      murmurPaintHead(page);
      murmurPaintLive(page);
      if (wasActive && !murmurTaskActive(murmurState)) { murmurLoadActivity(page, session); murmurHistoryLoad(page, session); }
      laterHub(function () { murmurPoll(page, session); }, murmurPolling() ? 700 : 1500);
    }, function () {
      laterHub(function () { murmurPoll(page, session); }, 3000);
    });
  }

  function murmurBoot(page) {
    murmurSession += 1;
    var session = murmurSession;
    murmurLiveKey = "";
    murmurTurn = null;
    murmurAbort = null;
    murmurHistory = [];
    murmurHistoryOpen = "";
    murmurPaintHead(page);
    murmurPaintReply(page);
    murmurPaintLive(page);
    Promise.allSettled([
      api("/agent/state").then(function (state) { if (session === murmurSession) murmurState = state || {}; }),
      api("/activity").then(function (reply) {
        if (session === murmurSession) {
          murmurActivity = (reply && reply.entries) || [];
          murmurCanUndo = Boolean(reply && reply.can_undo);
        }
      }),
      api("/agent/history").then(function (reply) { if (session === murmurSession) murmurHistory = (reply && reply.tasks) || []; })
    ]).then(function () {
      if (session !== murmurSession || hub.route !== "companion" || !page.isConnected) return;
      murmurPaintHead(page);
      murmurPaintLive(page);
      murmurPoll(page, session);
    });
  }

  function murmurTalk(page) {
    api("/write/prepare", { method: "POST" }).catch(function () {});
    companionSetOn(true).then(function () {
      if (hub.route !== "companion" || !page.isConnected) return;
      murmurTurn = { state: "info", text: "Murmur is at the top and listening. Speak, then pause. Click the dot to open its card and type instead." };
      murmurPaintReply(page); murmurPaintHead(page);
    });
  }

  function murmurStop(page) {
    if (murmurAbort) {
      try { murmurAbort.abort(); } catch (error) { void error; }
      murmurAbort = null;
    }
    if (murmurTurn && murmurTurn.state === "writing") { murmurTurn = null; murmurPaintReply(page); }
    api("/agent/stop", { method: "POST", body: "{}" }).then(function () {
      murmurRefreshState(page);
      murmurLoadActivity(page);
    }).catch(function () {});
  }

  function murmurResume(page, rule) {
    return api("/agent/resume", { method: "POST", body: JSON.stringify(rule ? { rule: rule } : { text: "Continue." }) }).then(function (state) {
      if (hub.route !== "companion" || !page.isConnected) return;
      murmurState = state || murmurState;
      murmurTurn = null;
      murmurPaintHead(page);
      murmurPaintReply(page);
      murmurPaintLive(page);
    }).catch(reportError);
  }

  function murmurRule(page) {
    var input = page.querySelector("#murmur-rule-input");
    var text = input ? input.value.trim() : "";
    murmurResume(page, text);
  }

  function murmurInsert(page) {
    if (!murmurTurn || !murmurTurn.text) return;
    api("/insert", { method: "POST", body: JSON.stringify({ text: murmurTurn.text }) }).then(function () {
      if (!murmurTurn) return;
      murmurTurn.note = "Inserted at the cursor."; murmurPaintReply(page);
    }).catch(function (error) {
      if (!murmurTurn) return;
      murmurTurn.note = (error && error.message) || "Could not insert the answer."; murmurPaintReply(page);
    });
  }

  function murmurUndo(page) {
    api("/activity/undo", { method: "POST" }).then(function (reply) {
      murmurTurn = { state: "info", text: (reply && reply.text) || "Last file change undone." };
      murmurPaintReply(page);
      murmurLoadActivity(page);
    }).catch(reportError);
  }

  function murmurConfirmAct(page, yes) {
    if (!murmurTurn || murmurTurn.state !== "confirm") return;
    api(yes ? "/write/confirm" : "/write/decline", { method: "POST", body: "{}" }).then(function (reply) {
      if (hub.route !== "companion" || !page.isConnected) return;
      murmurTurn = { state: yes ? "answer" : "info", text: (reply && reply.text) || (yes ? "Done." : "Nothing was pressed.") };
      murmurPaintReply(page);
      murmurRefreshState(page);
    }).catch(function (error) {
      murmurTurn = { state: "error", text: (error && error.message) || "That did not work." };
      murmurPaintReply(page); murmurRefreshState(page);
    });
  }

  async function murmurAskSend(page, text) {
    var order = String(text || "").trim();
    if (!order || (murmurTurn && murmurTurn.state === "writing")) return;
    if (murmurTaskActive(murmurState) || Boolean(murmurState && murmurState.status === "paused")) {
      var rest = murmurReplaceOrder(order);
      if (!rest) { if (await murmurSteer(page, order)) return; } else { await api("/agent/stop", { method: "POST", body: "{}" }).catch(function () {}); murmurState = Object.assign({}, murmurState, { busy: false, paused: false, status: "stopped" }); order = rest; }
    }
    var session = murmurSession;
    var turn = { state: "writing", text: "", note: "", request: order };
    murmurTurn = turn;
    var controller = new AbortController();
    murmurAbort = controller;
    murmurPaintReply(page);
    murmurPaintHead(page);
    try {
      var response = await fetch("/write", { method: "POST", headers: { "x-dictate-token": token, "content-type": "application/json" }, body: JSON.stringify({ text: order, at_cursor: false }), signal: controller.signal });
      if (!response.ok) {
        var failure = await failureOf(response, "Murmur did not answer.");
        if (response.status === 409 && await murmurSteer(page, order)) { if (murmurTurn === turn) murmurTurn = null; return; } throw failure;
      }
      var reader = response.body.getReader(), decoder = new TextDecoder(), buffer = "", chunk, lines;
      for (;;) {
        chunk = await reader.read();
        if (chunk.done) break;
        buffer += decoder.decode(chunk.value, { stream: true });
        lines = buffer.split("\n");
        buffer = lines.pop();
        for (var index = 0; index < lines.length; index += 1) {
          var line = lines[index].trim();
          if (line.indexOf("data:") !== 0) continue;
          var event = JSON.parse(line.slice(5));
          if (event.token) {
            turn.text += event.token;
            if (murmurTurn === turn && hub.route === "companion" && page.isConnected) murmurPaintReply(page);
          } else if (event.confirm) { turn.state = "confirm"; turn.text = event.confirm; }
          else if (event.paused) { turn.state = "paused"; turn.text = "Paused. Read the task below, add a rule or press Continue."; }
          else if (event.stopped) { turn.state = "info"; turn.text = "Stopped."; }
          else if (event.error) { turn.state = "error"; turn.text = event.error; }
          else if (event.text) { turn.state = "answer"; turn.text = event.text; }
        }
      }
      if (turn.state === "writing") {
        if (turn.text.trim()) turn.state = "answer";
        else { turn.state = "error"; turn.text = "No answer."; }
      }
    } catch (error) {
      if (error && error.name === "AbortError") {
        if (murmurTurn === turn) murmurTurn = null;
      } else {
        turn.state = "error";
        turn.text = (error && error.message) || "That did not work.";
      }
    } finally {
      if (murmurAbort === controller) murmurAbort = null;
      if (session === murmurSession && hub.route === "companion" && page.isConnected) {
        if (murmurTurn === turn) murmurPaintReply(page);
        murmurRefreshState(page);
        murmurLoadActivity(page);
      }
    }
  }

  function murmurClick(event, page) {
    var button = event.target.closest("[data-murmur-action]");
    if (!button) return false;
    var action = button.dataset.murmurAction;
    if (action === "stop") murmurStop(page);
    else if (action === "dismiss") {
      if (!(murmurTurn && murmurTurn.state === "writing")) murmurTurn = null;
      murmurPaintReply(page);
    } else if (action === "copy") { if (murmurTurn && murmurTurn.text) copyText(murmurTurn.text); }
    else if (action === "insert") murmurInsert(page);
    else if (action === "confirm") murmurConfirmAct(page, true);
    else if (action === "decline") murmurConfirmAct(page, false);
    else if (action === "continue" || action === "resume") murmurResume(page, "");
    else if (action === "refresh-activity") murmurLoadActivity(page);
    else if (action === "undo") murmurUndo(page);
    else if (action === "retry") murmurRetry(page, murmurTurn && murmurTurn.request);
    else murmurHistoryClick(action, button, page);
    return true;
  }

  function bindMurmurConsole(page) {
    var form = page.querySelector("#murmur-ask-form"), input = page.querySelector("#murmur-ask-input");
    if (form && input) form.addEventListener("submit", function (event) {
      event.preventDefault();
      var text = input.value.trim();
      if (!text) return;
      input.value = "";
      murmurAskSend(page, text);
    });
    var talk = page.querySelector("#murmur-talk");
    if (talk) talk.addEventListener("click", function () { murmurTalk(page); });
  }
