  function welcomePickKey() {
    if (welcome.murmur === "local") return "local";
    if (welcome.murmur === "server") return "server:" + (welcome.serverProvider || "ollama");
    if (welcome.murmur === "cli") {
      var command = (welcome.cliCommand || "").trim();
      return HUB_CLI_TOOLS.indexOf(command) !== -1 ? "cli:" + command : "cli:other";
    }
    return welcome.provider || "openai";
  }

  function welcomeChoiceCard(id, iconName, title, body, selected) {
    return (
      '<button type="button" class="welcome-card welcome-card-tri' + (selected ? " is-on" : "") + '" data-welcome-choice="' + esc(id) + '" aria-pressed="' + (selected ? "true" : "false") + '">' +
      '<span class="welcome-card-mark">' + icon(iconName, 24) + "</span>" +
      '<span class="welcome-card-main"><strong>' + esc(title) + "</strong><span>" + esc(body) + "</span></span>" +
      '<span class="welcome-card-check" aria-hidden="true">' + icon("check", 15) + "</span></button>"
    );
  }

  function welcomeChoose() {
    var readiness = welcome.readiness;
    var missing = readiness && Number(readiness.failed || 0) > 0 && Array.isArray(readiness.checks)
      ? readiness.checks.filter(function (check) { return !check.ok; })
      : [];
    return (
      '<div class="welcome-cards welcome-cards-tri" role="group" aria-label="What do you want to use?">' +
      welcomeChoiceCard("dictate", "mic", "Dictate", "Talk and your words appear where you are typing.", welcome.choice === "dictate") +
      welcomeChoiceCard("murmur", "pen", "Murmur", "Talk and Murmur does the task in your apps for you.", welcome.choice === "murmur") +
      welcomeChoiceCard("both", "waves", "Both", "Dictate anywhere, and let Murmur do tasks when you ask.", welcome.choice === "both") +
      "</div><p class=\"welcome-note\">You can change this later in Settings. Nothing here needs an account.</p>" +
      '<div class="welcome-demo"><p class="welcome-note">Not sure yet? See it work first. No model, no key, no network. It opens Notepad and types one line.</p>' +
      '<button type="button" class="btn" id="welcome-demo">Try the demo</button>' +
      '<div id="welcome-demo-result" role="status"></div></div>' +
      (missing.length
        ? '<p class="welcome-note welcome-error">This computer needs ' + missing.length + " thing(s) first. " + missing.map(function (check) { return esc(check.label) + ": " + esc(check.detail); }).join(" ") + "</p>"
        : "")
    );
  }

  function welcomeMicHtml() {
    var state = welcome.micState;
    var listening = state === "listening";
    var message =
      listening ? (welcome.heard ? "I can hear you. That is perfect." : "Speak now. The bar moves when you talk.")
      : state === "denied" ? "The microphone is not allowed. Allow microphone access for Murmur in your system settings, then press Test again. You can also keep going and fix it later."
      : state === "unsupported" ? "This screen cannot test the microphone. You can keep going and test it later in Dictation."
      : "Press the button and say a sentence. The bar should move when you speak.";
    return (
      '<div class="welcome-mic">' +
      '<button type="button" class="welcome-mic-btn' + (listening ? " is-live" : "") + (welcome.heard ? " is-heard" : "") + '" id="welcome-mic-test" aria-label="' + (listening ? "Stop microphone test" : "Test my microphone") + '">' + icon("mic", 34) + "</button>" +
      '<div class="welcome-level" aria-hidden="true"><span id="welcome-level-bar"></span></div>' +
      '<p class="welcome-note" id="welcome-mic-message" role="status">' + esc(message) + "</p></div>"
    );
  }

  function welcomeVoiceRow(row) {
    var on = welcome.model === row.id;
    var state = row.installed ? "Installed" : row.download ? "Downloading " + Math.round(Number(row.progress || 0) * 100) + "%" : "";
    var size = row.installed ? row.bytes : row.size || row.bytes || 0;
    return (
      '<button type="button" class="model-row pick-btn' + (on ? " is-active" : "") + '" data-welcome-choice="' + esc(row.id) + '" aria-pressed="' + (on ? "true" : "false") + '">' +
      '<span class="model-main"><strong>' + esc(row.name) + "</strong>" + hubFreeBadge() +
      (row.id === "parakeet" ? hubPickBadge() : "") +
      "<span>" + esc((row.licence || "open model") + " · " + bytesLabel(size)) + "</span></span>" +
      '<span class="model-side">' + (state ? '<span class="model-state">' + esc(state) + "</span>" : on ? icon("check", 16) : "") + "</span></button>"
    );
  }

  function welcomeVoiceRows() {
    var rows = hubModelRows("stt");
    if (!rows.length) rows = [
      { id: "parakeet", name: "Parakeet TDT 0.6B v3 (int8)", licence: "CC-BY-4.0", size: 660000000 },
      { id: "whisper", name: "Whisper Base (faster-whisper)", licence: "MIT", size: 145000000 }
    ];
    var top = ["parakeet", "whisper"];
    return rows.slice().sort(function (a, b) {
      var ai = top.indexOf(a.id), bi = top.indexOf(b.id);
      if (ai !== -1 || bi !== -1) return (ai === -1 ? 99 : ai) - (bi === -1 ? 99 : bi);
      return Number(a.size || a.bytes || 0) - Number(b.size || b.bytes || 0);
    });
  }

  function welcomeModelHtml() {
    return (
      '<div class="row"><div class="row-text"><strong>Main language</strong><span>Used for cleanup and AI Writer. The voice model gets the language automatically.</span></div>' +
      '<select class="input select" id="welcome-language" aria-label="Main language">' +
      LANGUAGES.map(function (pair) { return '<option value="' + pair[0] + '"' + (pair[0] === welcome.language ? " selected" : "") + ">" + esc(pair[1]) + "</option>"; }).join("") +
      "</select></div>" +
      '<div class="welcome-model-list"><p class="welcome-list-head">Voice models · all free on this computer</p>' +
      '<div class="rows" role="group" aria-label="Voice model">' + welcomeVoiceRows().map(welcomeVoiceRow).join("") + "</div></div>" +
      (welcome.note || (hub.models && hub.models.install_error) ? '<p class="welcome-note welcome-error" role="alert">' + esc(welcome.note || hub.models.install_error) + "</p>" : '<p class="welcome-note">Every voice model is free and runs on this computer. The download runs in the background, so you can keep going.</p>')
    );
  }

  function welcomePracticeHtml() {
    var settings = hub.settings || {};
    var models = hub.models || {};
    var ready = Boolean(models.dictation_ready);
    var busy = Boolean(models.installing) || hubModelRows("stt").some(function (row) { return row.download; });
    var shortcut = settings.shortcut || "Ctrl+Alt+D";
    var body = ready
      ? "Press the button, then press the shortcut in any app and say a sentence. Your words appear and then turn into clean text."
      : busy ? "Your voice model is still downloading. The shortcut is ready. Try it when the download finishes."
      : "No voice model is installed yet. You can continue and download one from the Dictation page.";
    return (
      '<div class="welcome-practice"><div class="welcome-keys">' + keysHtml(shortcut) + "</div>" +
      "<p class=\"welcome-note\">" + esc(body) + "</p>" +
      (ready && !welcome.tried ? '<button type="button" class="btn btn-primary" id="welcome-try">' + icon("mic", 15) + " Try it now</button>" : "") +
      (welcome.tried ? '<p class="welcome-note welcome-ok" role="status">Dictation started. Press ' + esc(shortcut) + " in any app and speak. Your words land at your cursor and are saved in History.</p>" : "") +
      "</div>"
    );
  }

  function welcomeLocalHtml() {
    var rows = hubModelRows("llm");
    var list = rows.length
      ? '<div class="welcome-model-list"><p class="welcome-list-head">AI models · all free on this computer</p>' +
        '<div class="filter-search model-search">' + icon("search", 14) + '<input class="input" id="welcome-local-search" type="search" value="' + esc(welcome.localQuery || "") + '" placeholder="Search models" aria-label="Search AI models" autocomplete="off" /></div>' +
        '<div class="rows" id="welcome-local-rows" role="group" aria-label="AI model">' +
        rows.map(function (row) {
          var on = (welcome.localModel || "writer") === row.id;
          var detail = [row.note, row.licence, bytesLabel(row.installed ? row.bytes : row.size || row.bytes || 0)].filter(Boolean).join(" · ");
          var state = row.installed ? "Installed" : row.download ? Math.round(Number(row.progress || 0) * 100) + "%" : "";
          var search = [row.id, row.name, row.note || "", row.licence || "", row.vision ? "vision screenshots" : ""].join(" ").toLowerCase();
          return (
            '<button type="button" class="model-row pick-btn' + (on ? " is-active" : "") + '" data-welcome-local-model="' + esc(row.id) + '" data-model-search="' + esc(search) + '" aria-pressed="' + (on ? "true" : "false") + '">' +
            '<span class="model-main"><strong>' + esc(row.name) + "</strong>" + hubLocalModelBadges(row) +
            "<span>" + esc(detail) + "</span></span>" +
            '<span class="model-side">' + (state ? '<span class="model-state">' + esc(state) + "</span>" : on ? icon("check", 16) : "") + "</span></button>"
          );
        }).join("") + '</div><p class="empty" id="welcome-local-empty" hidden>No model matches that name.</p></div>'
      : '<p class="empty">The model list could not be loaded. Open the AI Writer page after setup.</p>';
    return (
      '<div class="welcome-models-host">' + list +
      '<p class="welcome-note">Bigger models write better; smaller ones start faster. Vision models can read screenshots.</p></div>'
    );
  }

  function welcomeServerHtml() {
    var servers = ((hub.discover && hub.discover.servers) || []).slice().sort(function (a, b) {
      return (a.provider === welcome.serverProvider ? 0 : 1) - (b.provider === welcome.serverProvider ? 0 : 1);
    });
    var list = servers.length
      ? servers.map(function (server) {
          var models = server.models || [];
          var picks = models.length
            ? '<div class="welcome-inline" role="group" aria-label="Models on ' + esc(server.label) + '">' + models.slice(0, 12).map(function (model) {
                var on = welcome.serverProvider === server.provider && welcome.serverModel === model && welcome.serverBase === server.base;
                return '<button type="button" class="btn btn-sm' + (on ? " btn-primary" : "") + '" data-welcome-server-model="' + esc(model) + '" data-welcome-server-provider="' + esc(server.provider) + '" data-welcome-server-base="' + esc(server.base) + '" aria-pressed="' + (on ? "true" : "false") + '">' + esc(model) + "</button>";
              }).join("") + "</div>"
            : '<p class="welcome-note">' + esc(server.label) + " answered, but it has no models yet. Load a model there, then search again.</p>";
          return '<div class="welcome-sub"><p class="welcome-sub-title">' + esc(server.label) + hubFreeBadge() + '<span class="row-val">' + esc(server.base) + "</span></p>" + picks + "</div>";
        }).join("")
      : hub.discover
        ? '<p class="welcome-note">No local AI server answered yet. Start Ollama or LM Studio, then press Search again. You can also type the server and model below.</p>'
        : '<p class="welcome-note">Murmur could not search for local servers just now. Press Search again, or type the server and model below.</p>';
    var providers = hubServerProviders();
    var chosen = hubProvider(welcome.serverProvider);
    return (
      '<div class="welcome-models-host">' +
      '<p class="welcome-list-head">' + esc(chosen ? chosen.label : welcome.serverProvider) + ' on this computer</p>' +
      '<div class="actions-row welcome-discover"><button type="button" class="btn btn-sm" id="welcome-discover"' + (welcomeDiscoverBusy ? " disabled" : "") + ">" + icon("refresh", 12) + (welcomeDiscoverBusy ? " Searching…" : " Search for local servers") + '</button><span class="row-val">Free · stays on this computer</span></div>' +
      list +
      '<details class="adv"' + (servers.length ? "" : " open") + '><summary>Type the server and model myself<span class="adv-state">' + esc(welcome.serverModel || "not set") + '</span></summary><div class="adv-body">' +
      '<div class="row"><div class="row-text"><strong>Local server</strong><span>Ollama, LM Studio or LocalAI on this computer. Nothing leaves it.</span></div>' +
      '<select class="input select" id="welcome-server-provider" aria-label="Local server">' +
      providers.map(function (item) { return '<option value="' + esc(item.name) + '"' + (item.name === welcome.serverProvider ? " selected" : "") + ">" + esc(item.label) + "</option>"; }).join("") + "</select></div>" +
      '<div class="row"><div class="row-text"><strong>Model</strong><span>The model name your server has loaded, for example qwen2.5:7b.</span></div>' +
      '<input class="input" id="welcome-server-model" value="' + esc(welcome.serverModel) + '" placeholder="qwen2.5:7b" aria-label="Model" /></div>' +
      "</div></details></div>"
    );
  }

  function welcomeCliHtml() {
    var command = (welcome.cliCommand || "").trim();
    var known = HUB_CLI_TOOLS.indexOf(command) !== -1;
    var tool = hubCliTools().filter(function (item) { return item.name === command; })[0];
    var missing = Boolean(tool && tool.found === false);
    var detected = Boolean(tool && tool.found === true);
    var hint = !command
      ? "Type the command for the tool you use, for example claude or opencode."
      : missing ? "Murmur did not find “" + command + "” on this computer. Install it first, or pick another tool above."
      : detected ? "Detected on your PC. Murmur asks the tool you already use. That tool keeps its own sign-in and may have its own price."
      : "Murmur asks the tool you already use. That tool keeps its own sign-in and may have its own price.";
    var chooser = known
      ? '<p class="cli-models-title">Model in <strong>' + esc(HUB_CLI_LABELS[command] || command) + "</strong></p>" + hubCliModelHtml(command, welcome.cliModel || "", welcome.cliQuery || "", Boolean(welcome.cliFree), "welcome")
      : '<div class="row"><div class="row-text"><strong>Command</strong><span>A command name like claude or opencode. A full path works too.</span></div><input class="input" id="welcome-cli-command" value="' + esc(welcome.cliCommand) + '" placeholder="claude" aria-label="CLI command" /></div>';
    return (
      '<div class="welcome-models-host">' +
      (hub.discover ? "" : '<p class="welcome-note">Murmur could not check which tools are installed. Pick a tool above or type a command.</p>') +
      (known ? '<div id="welcome-cli-wrap">' + chooser + "</div>" : chooser) +
      '<p class="welcome-note' + (missing ? " welcome-error" : "") + '">' + esc(hint) + "</p></div>"
    );
  }

  function welcomeApiHtml() {
    var current = hubProvider(welcome.provider);
    var label = current ? current.label : welcome.provider;
    var models = (current && current.models) || [];
    var picks = models.map(function (model) {
      var on = welcome.apiModel === model;
      return '<button type="button" class="btn btn-sm' + (on ? " btn-primary" : "") + '" data-welcome-api-model="' + esc(model) + '" aria-pressed="' + (on ? "true" : "false") + '">' + esc(model) + "</button>";
    }).join("");
    var keySaved = Boolean(hub.settings && hub.settings.writer_api_key_set && hub.settings.writer_provider === welcome.provider);
    return (
      '<div class="welcome-models-host"><p class="welcome-list-head">' + (models.length ? "Models for " : "Set up ") + esc(label) + "</p>" +
      (picks ? '<div class="welcome-inline" role="group" aria-label="Suggested models">' + picks + "</div>" : "") +
      '<p class="welcome-note">' + esc(hubProviderHint(welcome.provider)) + "</p>" +
      '<div class="row"><div class="row-text"><strong>Model</strong><span>Pick a suggested model above or type its exact name.</span></div><input class="input" id="welcome-api-model" value="' + esc(welcome.apiModel) + '" placeholder="' + esc(models[0] || "Model name") + '" aria-label="Model" /></div>' +
      '<div class="row"><div class="row-text"><strong>API key</strong><span>' + (keySaved ? "A key is already stored on this computer for this provider. Leave this empty to keep it." : "Protected by Windows for your account. It goes only to the provider you pick.") + '</span></div><input class="input" id="welcome-api-key" type="password" value="' + esc(welcome.apiKey) + '" placeholder="' + (keySaved ? "Saved" : "Paste your key") + '" aria-label="API key" autocomplete="off" /></div>' +
      (welcome.provider === "custom"
        ? '<div class="row"><div class="row-text"><strong>Server address</strong><span>It must start with https://. http:// works only for a server on this computer.</span></div><input class="input" id="welcome-api-base" value="' + esc(welcome.apiBase) + '" placeholder="https://…/v1" aria-label="Server address" /></div>'
        : "") +
      "</div>"
    );
  }

  function welcomeMurmurHtml() {
    var panels = welcome.murmur === "local" ? welcomeLocalHtml()
      : welcome.murmur === "server" ? welcomeServerHtml()
      : welcome.murmur === "cli" ? welcomeCliHtml()
      : welcomeApiHtml();
    var saved = hub.settings && hub.settings.writer_api_key_set ? (hub.settings.writer_provider || "") : "";
    return (
      hubAiPickHtml(welcomePickKey(), saved, welcome.aiQuery, "data-welcome-pick", "welcome-ai-search") +
      '<div class="welcome-picked">' + panels + "</div>" +
      (welcome.note ? '<p class="welcome-note welcome-error" role="alert">' + esc(welcome.note) + "</p>" : "") +
      '<p class="welcome-note">You can change all of this later on the AI Writer page.</p>'
    );
  }

  function welcomeDoneState() {
    var models = hub.models || {};
    var writer = hub.writer || {};
    var ready = Boolean(models.dictation_ready);
    var sttBusy = Boolean(models.installing) || hubModelRows("stt").some(function (row) { return row.download; });
    var local = !writer.provider || writer.provider === "local";
    var llmBusy = local && hubModelRows("llm").some(function (row) { return row.download; });
    var wantsVoice = welcome.choice !== "murmur";
    var wantsWriter = welcome.choice !== "dictate";
    return {
      ready: ready,
      busy: (wantsVoice && sttBusy) || (wantsWriter && llmBusy),
      missing: wantsVoice && !ready && !sttBusy,
      local: local,
      writer: writer
    };
  }

  function welcomeDoneHtml() {
    var settings = hub.settings || {};
    var done = welcomeDoneState();
    var ready = done.ready;
    var shortcut = settings.shortcut || "Ctrl+Alt+D";
    var lines = [];
    if (welcome.choice !== "murmur") {
      lines.push(ready ? "Your voice model is ready. Press " + shortcut + " in any app and talk." : done.busy ? "Your voice model is downloading. Press " + shortcut + " in any app when it finishes." : "No voice model is installed yet. Open the Dictation page and download one.");
    }
    if (welcome.choice !== "dictate") {
      var writer = done.writer;
      var activeLocal = welcome.murmur === "local" ? (welcome.localModel || "writer") : writer.active;
      var row = hubModelRows("llm").filter(function (item) { return item.id === activeLocal; })[0] || {};
      if (done.local) {
        lines.push(writer.ready
          ? "AI Writer is ready with " + (row.name || "the local model") + "."
          : row.installed
            ? "AI Writer's model " + (row.name || "") + " is installed. Press Start AI Writer on the AI Writer page to use it."
            : row.download
              ? "AI Writer's model " + (row.name || "") + " is downloading (" + bytesLabel(row.size) + "). The AI Writer page shows the progress."
              : "AI Writer's model " + (row.name || "you picked") + " downloads after your voice model finishes. The AI Writer page shows progress and lets you start it.");
      } else {
        lines.push(writer.ready
          ? "AI Writer and Murmur are ready with " + (writer.provider_label || writer.provider) + (writer.model ? " (" + writer.model + ")" : "") + "."
          : writer.error ? "AI Writer needs one thing: " + writer.error
          : "AI Writer and Murmur are set to use " + (writer.provider_label || writer.provider) + (writer.model ? " (" + writer.model + ")" : "") + ". It checks the connection on your first request.");
      }
    }
    lines.push("Your words are saved in History. Press Ctrl+K any time to search and run commands.");
    return (
      '<div class="welcome-done"><span class="welcome-done-badge" aria-hidden="true">' + icon("check", 30) + "</span>" +
      '<p class="welcome-big">' + (done.busy ? "Your download is still running." : done.missing ? "Your voice model is not installed yet." : "You are ready.") + "</p>" +
      '<ul class="welcome-summary">' + lines.map(function (line) { return "<li>" + esc(line) + "</li>"; }).join("") + "</ul>" +
      '<button type="button" class="btn btn-primary welcome-finish" id="welcome-finish">' + icon("check", 15) + " Start using Murmur</button></div>"
    );
  }

  function welcomeBody(step) {
    if (step === "choose") return welcomeChoose();
    if (step === "mic") return welcomeMicHtml();
    if (step === "model") return welcomeModelHtml();
    if (step === "practice") return welcomePracticeHtml();
    if (step === "murmur") return welcomeMurmurHtml();
    return welcomeDoneHtml();
  }

  function welcomeTitles(step) {
    if (step === "done") {
      var done = welcomeDoneState();
      if (done.busy) return ["Almost there.", "Your download finishes on its own."];
      if (done.missing) return ["One step is left.", "Open Dictation to download a voice model."];
      return ["You are ready.", "Here is what happens now."];
    }
    return {
      choose: ["What do you want to use?", "Pick one. You can change it later."],
      mic: ["Can I hear you?", "Murmur needs your microphone to hear you."],
      model: ["How should I hear you?", "Pick one voice model. All are free and run on this computer."],
      practice: ["Try it once", "One real dictation is worth ten paragraphs."],
      murmur: ["How should Murmur work?", "Pick one below. All of them do the same work."]
    }[step];
  }

  function welcomeProgress(steps, current) {
    return (
      '<div class="welcome-progress" role="progressbar" aria-label="Setup progress" aria-valuemin="1" aria-valuemax="' + steps.length + '" aria-valuenow="' + (current + 1) + '" aria-valuetext="Step ' + (current + 1) + " of " + steps.length + '">' +
      steps.map(function (name, index) {
        return '<span class="welcome-seg' + (index < current ? " is-done" : index === current ? " is-on" : "") + '"></span>';
      }).join("") + "</div>"
    );
  }
