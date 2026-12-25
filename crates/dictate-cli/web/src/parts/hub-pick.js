  var HUB_FREE_TIER = { gemini: "Free tier", groq: "Free tier", openrouter: "Free models" };
  var HUB_API_STATUS = { gemini: "Free tier · daily limits", groq: "Free tier · rate limits", openrouter: "Free models · daily limits" };
  var HUB_API_ORDER = ["gemini", "groq", "openrouter", "openai", "anthropic", "deepseek", "mistral", "xai", "moonshot", "cerebras", "together", "fireworks", "custom"];
  var HUB_API_FALLBACK = [["gemini", "Google Gemini"], ["groq", "Groq"], ["openrouter", "OpenRouter"], ["openai", "OpenAI"], ["anthropic", "Anthropic"], ["deepseek", "DeepSeek"], ["mistral", "Mistral"], ["xai", "xAI Grok"], ["moonshot", "Moonshot Kimi"], ["cerebras", "Cerebras"], ["together", "Together AI"], ["fireworks", "Fireworks AI"], ["custom", "OpenAI-compatible"]];
  var HUB_CLI_TOOLS = ["claude", "codex", "opencode", "kilocode", "gemini"];
  var HUB_CLI_LABELS = { claude: "Claude Code", codex: "Codex", opencode: "opencode", kilocode: "Kilo Code", gemini: "Gemini CLI" };

  function hubBadge(label, tone) {
    return '<b class="badge badge-' + (tone || "muted") + '">' + esc(label) + "</b>";
  }

  function hubFreeBadge() { return hubBadge("Free", "free"); }

  function hubPickBadge() { return hubBadge("Murmur Pick", "rec"); }

  function hubLocalModelBadges(row) {
    var out = hubFreeBadge();
    if (row.recommended) out += hubPickBadge();
    if (row.vision) out += hubBadge("Vision", "muted");
    if (row.tag && !(row.vision && row.tag === "Vision")) out += hubBadge(row.tag + (row.ram_gb ? " · " + row.ram_gb + " GB RAM" : ""), "muted");
    return out;
  }

  function hubProviders() { return (hub.writer && hub.writer.providers) || []; }

  function hubApiProviders() {
    var rows = hubProviders().filter(function (row) { return row.kind === "api" || row.name === "custom"; });
    if (!rows.length) rows = HUB_API_FALLBACK.map(function (pair) { return { name: pair[0], label: pair[1], kind: pair[0] === "custom" ? "server" : "api", models: [] }; });
    return rows.slice().sort(function (a, b) {
      var ai = HUB_API_ORDER.indexOf(a.name), bi = HUB_API_ORDER.indexOf(b.name);
      return (ai === -1 ? 99 : ai) - (bi === -1 ? 99 : bi);
    });
  }

  function hubServerProviders() {
    var rows = hubProviders().filter(function (row) { return row.kind === "server" && row.name !== "custom"; });
    return rows.length ? rows : [{ name: "ollama", label: "Ollama", models: [] }, { name: "lmstudio", label: "LM Studio", models: [] }, { name: "localai", label: "LocalAI", models: [] }];
  }

  function hubProvider(name) {
    var found = hubProviders().filter(function (row) { return row.name === name; })[0];
    return found || hubApiProviders().filter(function (row) { return row.name === name; })[0] || null;
  }

  function hubProviderModels(name) {
    var row = hubProvider(name);
    return (row && row.models) || [];
  }

  function hubProviderFree(name) { return HUB_FREE_TIER[name] || ""; }

  function hubProviderBadge(name) {
    var label = hubProviderFree(name);
    return label ? hubBadge(label, "free") : "";
  }

  function hubProviderTag(name) {
    if (name === "local" || name === "ollama" || name === "lmstudio" || name === "localai") return hubFreeBadge();
    if (name === "cli") return hubBadge("No API key", "muted");
    return hubProviderBadge(name);
  }

  function hubProviderHint(name) {
    if (name === "local") return "Runs on this computer and stays offline. Pick a free local model in the list below.";
    if (name === "cli") return "Murmur uses a tool already detected on your PC. No API key. The tool keeps its own sign-in and price.";
    if (name === "ollama" || name === "lmstudio" || name === "localai") return "Uses a free AI server on this computer. Your words stay here.";
    if (name === "gemini") return "Google's API has a free tier with daily limits, and the free tier may use your content to improve Google's products. Paid use removes the limits.";
    if (name === "groq") return "Groq's API has a free tier with rate limits and paid tiers for more. Needs your key.";
    if (name === "openrouter") return "One key for many models. Names ending in :free cost nothing, with daily limits. Other models use credits.";
    if (name === "custom") return "Any server or API that uses the OpenAI format. http:// works only for a server on this computer; use https:// for others. The request and a summary of the target window go to that server.";
    return "A cloud API. Needs your own key; the provider bills you directly. The request and a summary of the target window go to this provider.";
  }

  function hubAllProviders() {
    var rows = hubProviders();
    if (rows.length) return rows;
    return [{ name: "local", label: "Local llama-server", kind: "builtin", base: "", models: [] }, { name: "cli", label: "CLI agent", kind: "cli", base: "", models: [] }].concat(hubApiProviders());
  }

  async function hubDiscover() {
    try {
      hub.discover = await api("/write/discover", { fresh: true });
    } catch (error) {
      hub.discover = hub.discover || null;
    }
    return hub.discover;
  }

  function hubToolFound(name) {
    var tools = (hub.discover && hub.discover.tools) || [];
    var row = tools.filter(function (tool) { return tool.name === name; })[0];
    return row ? Boolean(row.found) : null;
  }

  function hubServerFound(name) {
    var servers = (hub.discover && hub.discover.servers) || [];
    return servers.some(function (row) { return row.provider === name; });
  }

  function hubTools() {
    return HUB_CLI_TOOLS.map(function (name) {
      return { name: name, found: hubToolFound(name) };
    });
  }

  function hubCliTools() {
    return HUB_CLI_TOOLS.map(function (name) {
      var found = hubToolFound(name);
      return {
        name: name,
        label: HUB_CLI_LABELS[name] || name,
        found: found,
        status: found === true ? "Detected on your PC · no API key" : found === false ? "Not found on this computer" : "Not checked yet",
        badge: found === true ? hubBadge("Detected", "free") : found === false ? hubBadge("Not found", "muted") : ""
      };
    });
  }

  function hubProviderStatus(name, savedKey) {
    if (name === "local") return "Runs offline · free";
    if (name === "ollama" || name === "lmstudio" || name === "localai") return hubServerFound(name) ? "Found on this computer · free" : "Not running yet · free";
    if (name === "custom") return "Your own OpenAI-compatible address";
    var base = HUB_API_STATUS[name] || "Paid API · needs your key";
    if (!savedKey) return base;
    return HUB_API_STATUS[name] ? "Key saved · " + base.charAt(0).toLowerCase() + base.slice(1) : "Key saved · paid API";
  }

  function hubProviderSearch(name) {
    var row = hubProvider(name) || {};
    var extra = name === "local" ? "pc computer offline built in llama" : name === "cli" ? "cli terminal command tool agent" : "api key cloud internet";
    return [name, row.label, hubProviderHint(name), hubProviderStatus(name, false), (row.models || []).join(" "), extra].join(" ").toLowerCase();
  }

  function hubAiPickGroups(selected, saved) {
    var pc = [{ key: "local", label: "Local model", badge: hubFreeBadge(), sub: hubProviderStatus("local"), iconName: "download", search: hubProviderSearch("local") }];
    hubServerProviders().forEach(function (row) {
      pc.push({ key: "server:" + row.name, label: row.label, badge: hubFreeBadge(), sub: hubProviderStatus(row.name), iconName: "blob", search: hubProviderSearch(row.name) + " server local" });
    });
    var cli = hubCliTools().map(function (tool) {
      return { key: "cli:" + tool.name, label: tool.label, badge: tool.badge, sub: tool.status, iconName: "keyboard", search: (tool.name + " " + tool.label + " cli command tool agent terminal").toLowerCase() };
    });
    cli.push({ key: "cli:other", label: "Another command", badge: hubBadge("No API key", "muted"), sub: "Type a command yourself", iconName: "keyboard", search: "another other custom cli command tool agent" });
    var api = hubApiProviders().map(function (row) {
      return { key: row.name, label: row.label, badge: hubProviderBadge(row.name), sub: hubProviderStatus(row.name, saved === row.name), iconName: "globe", search: hubProviderSearch(row.name) };
    });
    return [
      { title: "On this computer", note: "Free · stay offline", iconName: "download", rows: pc },
      { title: "CLI tools on this computer", note: "No API key", iconName: "keyboard", rows: cli },
      { title: "API providers", note: "Need a key from the provider", iconName: "globe", rows: api }
    ].map(function (group) {
      group.rows = group.rows.map(function (row) {
        row.selected = row.key === selected;
        return row;
      });
      return group;
    });
  }

  function hubAiPickRowsHtml(selected, saved, query, attr) {
    var q = String(query || "").trim().toLowerCase();
    var html = hubAiPickGroups(selected, saved).map(function (group) {
      var rows = group.rows.filter(function (row) { return !q || row.search.indexOf(q) !== -1; });
      if (!rows.length) return "";
      return '<div class="ai-pick-group"><p class="ai-pick-head">' + icon(group.iconName, 12) + "<span>" + esc(group.title) + '</span><span class="ai-pick-note">' + esc(group.note) + "</span></p>" +
        '<div class="ai-pick-rows" role="group" aria-label="' + esc(group.title) + '">' + rows.map(function (row) {
          return '<button type="button" class="ai-pick-btn' + (row.selected ? " is-on" : "") + '" ' + attr + '="' + esc(row.key) + '" aria-pressed="' + (row.selected ? "true" : "false") + '">' +
            '<span class="ai-pick-mark">' + icon(row.iconName, 15) + "</span>" +
            '<span class="ai-pick-main"><strong>' + esc(row.label) + (row.badge || "") + "</strong><span>" + esc(row.sub) + "</span></span>" +
            '<span class="ai-pick-check" aria-hidden="true">' + icon("check", 13) + "</span></button>";
        }).join("") + "</div></div>";
    }).join("");
    return html || '<p class="ai-pick-empty">No match. Try “local”, “claude”, “free” or “gemini”.</p>';
  }

  function hubAiPickHtml(selected, saved, query, attr, inputId, actionHtml) {
    return '<div class="ai-pick-bar"><div class="filter-search ai-pick-search">' + icon("search", 14) +
      '<input class="input" id="' + esc(inputId) + '" type="search" value="' + esc(query || "") + '" placeholder="Search models, tools and providers" aria-label="Search AI choices" autocomplete="off" /></div>' + (actionHtml || "") + "</div>" +
      '<div class="ai-pick-picker" id="' + esc(inputId) + '-list">' +
      hubAiPickRowsHtml(selected, saved, query, attr) + "</div>";
  }

  function bindAiPick(root, inputId, attr, selectedKey, onChange, onQuery) {
    var input = root.querySelector("#" + inputId);
    var list = root.querySelector("#" + inputId + "-list");
    if (input && list) input.addEventListener("input", function () {
      if (onQuery) onQuery(input.value);
      var saved = (hub.settings && hub.settings.writer_api_key_set && hub.settings.writer_provider) || "";
      list.innerHTML = hubAiPickRowsHtml(selectedKey(), saved, input.value, attr);
    });
    if (list) list.addEventListener("click", function (event) {
      var button = event.target && event.target.closest ? event.target.closest("[" + attr + "]") : null;
      if (button) onChange(button.getAttribute(attr));
    });
  }
