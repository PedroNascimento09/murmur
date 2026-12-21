  function writerCliChooserHtml(tool, selected) {
    return '<p class="cli-models-title">Model in <strong>' + esc(HUB_CLI_LABELS[tool] || tool) + "</strong></p>" +
      hubCliModelHtml(tool, selected, writerCliQuery, writerCliFree, "writer");
  }

  function writerCliRefresh(page, tool) {
    var wrap = page.querySelector("#writer-cli-wrap");
    if (!wrap) return;
    var model = page.querySelector("#writer-model");
    wrap.innerHTML = writerCliChooserHtml(tool, model ? model.value : "");
  }

  function writerCliLoadModels(page, tool) {
    writerCliRefresh(page, tool);
    hubCliLoad(tool, function () {
      if (hub.route !== "writer") return;
      var provider = page.querySelector("#writer-provider");
      var command = page.querySelector("#writer-command");
      var current = command ? String(command.value || "").trim() : "";
      if (!provider || provider.value !== "cli" || current !== tool) return;
      var search = page.querySelector("#writer-cli-search");
      var focused = Boolean(search && document.activeElement === search);
      writerCliRefresh(page, tool);
      if (focused) {
        var next = page.querySelector("#writer-cli-search");
        if (next) { next.focus(); next.setSelectionRange(next.value.length, next.value.length); }
      }
    });
  }

  function writerHint(provider, external) {
    if (provider === "local" && external) return "Runs on this computer and stays offline. Another AI is active now; press Use on a model below to switch.";
    return hubProviderHint(provider);
  }

  function writerLocalHtml(rows, activeId, busy, external) {
    return (
      '<div class="filter-search model-search">' + icon("search", 14) +
      '<input class="input" id="writer-local-search" type="search" placeholder="Search local models" aria-label="Search local AI models" autocomplete="off" /></div>' +
      '<div class="rows" id="writer-local-rows">' + writerLocalRowsHtml(rows, activeId, busy, external) + "</div>" +
      '<p class="empty" id="writer-local-empty" hidden>No model matches that name.</p>' +
      '<p class="note">All local models are free and run on this computer. Bigger models write better; smaller ones start faster.</p>'
    );
  }

  function writerServerModelsHtml(provider) {
    if (!provider || provider.name === "custom" || provider.kind !== "server") return "";
    var servers = ((hub.discover && hub.discover.servers) || []).filter(function (row) { return row.provider === provider.name; });
    if (!servers.length) return hub.discover
      ? '<p class="note">' + esc(provider.label || provider.name) + " is not answering yet. Start it on this computer, then press Search again.</p>"
      : "";
    return servers.map(function (server) {
      var models = server.models || [];
      var body = models.length
        ? '<div class="writer-picks" role="group" aria-label="Models on ' + esc(server.label) + '">' + models.slice(0, 16).map(function (model) {
            return '<button type="button" class="btn btn-sm" data-writer-server-model="' + esc(model) + '" data-writer-server-provider="' + esc(server.provider) + '" data-writer-server-base="' + esc(server.base) + '">Use ' + esc(model) + "</button>";
          }).join("") + "</div>"
        : '<p class="empty">' + esc(server.label) + " answered, but it has no models yet. Load a model there, then press Search again.</p>";
      return '<div class="row"><div class="row-text"><strong>' + esc(server.label) + " found</strong><span>" + esc(server.base) + "</span></div></div>" + body;
    }).join("");
  }

  function writerRefreshServer(page, provider) {
    hubDiscover().then(function () {
      if (hub.route !== "writer") return;
      var current = page.querySelector("#writer-provider");
      if (!current || current.value !== provider.name) return;
      var serverModels = page.querySelector("#writer-server-models");
      var html = writerServerModelsHtml(provider);
      if (serverModels) {
        serverModels.innerHTML = html;
        serverModels.hidden = !html || provider.kind !== "server";
      }
    });
  }

  function writerEngineHtml(settings, state, localRows, localBusy) {
    var provider = settings.writer_provider || "local";
    var command = String(settings.writer_command || "").trim();
    var current = writerProvider(provider) || { name: provider, label: provider, base: "", models: [], kind: "builtin" };
    var hints = (current.models || []).map(function (model) { return '<option value="' + esc(model) + '"></option>'; }).join("");
    var keySet = Boolean(settings.writer_api_key_set && settings.writer_provider === provider);
    var isCli = current.kind === "cli";
    var usesServer = current.kind === "api" || current.kind === "server";
    var external = Boolean(state.provider && state.provider !== "local");
    var active = external ? "" : state.active;
    var baseHint = current.base ? " (" + current.base + ")" : "";
    var knownTool = isCli && HUB_CLI_TOOLS.indexOf(command) !== -1 ? command : "";
    var title = knownTool ? (HUB_CLI_LABELS[knownTool] || knownTool) : current.label;
    var saved = settings.writer_api_key_set ? (settings.writer_provider || "") : "";
    var serverModels = writerServerModelsHtml(current);
    return (
      hubAiPickHtml(writerPickKey(provider, command), saved, writerProviderQuery, "data-writer-provider-pick", "writer-provider-search",
        '<button type="button" class="btn btn-sm" id="writer-discover-refresh"' + (writerDiscoverBusy ? " disabled" : "") + ">" + icon("refresh", 12) + (writerDiscoverBusy ? " Searching…" : " Search again") + "</button>") +
      '<div class="ai-setup" id="writer-provider-setup">' +
      '<p class="ai-setup-title">Set up <strong id="writer-provider-name">' + esc(title) + '</strong> <span id="writer-provider-badge">' + hubProviderTag(provider) + "</span></p>" +
      '<p class="note" id="writer-provider-hint">' + esc(writerHint(provider, external)) + "</p>" +
      '<div data-writer-kind="builtin"' + (current.kind === "builtin" ? "" : " hidden") + ">" + writerLocalHtml(localRows, active, localBusy, external) + "</div>" +
      '<div class="row" data-writer-kind="cli" data-writer-command-row' + (isCli && !knownTool ? "" : " hidden") + '><div class="row-text"><strong>CLI command</strong><span>A command name like claude or opencode. A full path works too.</span></div><input class="input" id="writer-command" value="' + esc(settings.writer_command || "") + '" placeholder="claude" /></div>' +
      '<div data-writer-kind="cli" id="writer-cli-wrap"' + (knownTool ? "" : " hidden") + ">" + (knownTool ? writerCliChooserHtml(knownTool, settings.writer_model || "") : "") + "</div>" +
      '<div data-writer-kind="server"' + (usesServer && serverModels ? "" : " hidden") + ' id="writer-server-models">' + serverModels + "</div>" +
      '<div class="row" data-writer-kind="api server"' + (usesServer ? "" : " hidden") + '><div class="row-text"><strong>Server address</strong><span>Empty uses the provider default' + esc(baseHint) + '.</span></div><input class="input" id="writer-base-url" value="' + esc(settings.writer_base_url || "") + '" placeholder="' + esc(current.base || "https://…/v1") + '" /></div>' +
      '<div class="row" data-writer-kind="api server"' + (usesServer ? "" : " hidden") + '><div class="row-text"><strong>Model</strong><span>Pick a suggested model below or type its exact name.</span></div><input class="input" id="writer-model" list="writer-model-hints" value="' + esc(settings.writer_model || "") + '" placeholder="' + esc((current.models || [])[0] || (current.kind === "server" ? "Model from the server" : "gpt-4o-mini")) + '" /><datalist id="writer-model-hints">' + hints + "</datalist></div>" +
      '<div class="writer-picks" id="writer-model-picks" role="group" aria-label="Suggested models" data-writer-kind="api server"' + (usesServer ? "" : " hidden") + ">" + writerModelPicks(current, settings.writer_model || "") + "</div>" +
      '<div class="row" data-writer-kind="api server"' + (usesServer ? "" : " hidden") + '><div class="row-text"><strong>API key</strong><span id="writer-api-key-note">' + (keySet ? "Saved for this provider; leave blank to keep it." : current.kind === "api" ? "Needed for this provider. Protected by Windows for your account." : "Optional for a local server. Protected by Windows for your account.") + '</span></div><input class="input" id="writer-api-key" type="password" placeholder="' + (keySet ? "Saved" : "sk-…") + '" autocomplete="off" /></div>' +
      '<details class="adv" data-writer-kind="api server"' + (usesServer ? "" : " hidden") + '><summary>More settings<span class="adv-state">Context and vision</span></summary><div class="adv-body">' +
      '<div class="row"><div class="row-text"><strong>Context window</strong><span>How much text the model keeps in mind. 0 picks a safe default.</span></div><input class="input" id="writer-context" type="number" min="0" max="1000000" value="' + Number(settings.writer_context_window || 0) + '" /></div>' +
      '<div class="row"><div class="row-text"><strong>Vision</strong><span>Auto checks the model. On sends screenshots. Off reads only the text on screen.</span></div><select class="input select" id="writer-vision" aria-label="Murmur vision">' + [["auto", "Auto"], ["on", "On"], ["off", "Off"]].map(function (item) { return '<option value="' + item[0] + '"' + (item[0] === (settings.writer_vision || "auto") ? " selected" : "") + ">" + item[1] + "</option>"; }).join("") + "</select></div>" +
      "</div></details>" +
      '<div class="actions-row" data-writer-save-row data-writer-kind="api server cli"' + (usesServer || isCli ? "" : " hidden") + '><button type="button" class="btn btn-sm btn-primary" id="writer-provider-save">Save and use</button><span class="row-val" id="writer-provider-state"></span></div>' +
      "</div>"
    );
  }
