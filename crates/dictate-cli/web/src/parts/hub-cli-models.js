  var hubCliModels = {};
  var HUB_CLI_LISTED = { opencode: true, kilocode: true };
  var HUB_CLI_STATIC = { claude: ["sonnet", "opus", "haiku"] };
  var HUB_CLI_BRANDS = { opencode: "OpenCode", "github-copilot": "GitHub Copilot", openrouter: "OpenRouter", anthropic: "Anthropic", openai: "OpenAI", google: "Google", deepseek: "DeepSeek", qwen: "Qwen", meta: "Meta", mistral: "Mistral", xai: "xAI", nvidia: "NVIDIA", moonshot: "Moonshot", minimax: "MiniMax", zhipu: "Zhipu", "z-ai": "Z.ai", kilo: "Kilo", "kilo-auto": "Kilo Auto", bytedance: "ByteDance", amazon: "Amazon", alibaba: "Alibaba", microsoft: "Microsoft", perplexity: "Perplexity", cohere: "Cohere", "arcee-ai": "Arcee AI", inception: "Inception", liquid: "Liquid", "prime-intellect": "Prime Intellect", scaledown: "ScaleDown", recursive: "Recursive", stepfun: "StepFun", tencent: "Tencent", xiaomi: "Xiaomi" };

  function hubCliModelFree(tool, model) {
    if (tool === "opencode") return model === "opencode/big-pickle" || /-free$/i.test(model);
    if (tool === "kilocode") return /(:free|\/free|-free)$/i.test(model);
    return false;
  }

  function hubCliPretty(text) {
    var value = String(text || "").trim();
    if (!value) return "Other";
    if (HUB_CLI_BRANDS[value]) return HUB_CLI_BRANDS[value];
    return value.split(/[-_]/).filter(Boolean).map(function (part) {
      return part.charAt(0).toUpperCase() + part.slice(1);
    }).join(" ");
  }

  function hubCliModelParts(tool, model) {
    if (tool === "opencode" || tool === "kilocode") {
      var segments = String(model).split("/");
      if (segments.length >= 2) {
        var groupKey = tool === "kilocode" ? segments[1].replace(/^~/, "") : segments[0];
        var rest = segments.slice(tool === "kilocode" ? 2 : 1).join("/");
        var title = rest || model;
        if (tool === "kilocode" && title.toLowerCase() === "free") title = "Free model";
        return { group: groupKey, groupLabel: hubCliPretty(groupKey), title: title, sub: model };
      }
      return { group: "other", groupLabel: "Other", title: model, sub: "" };
    }
    return { group: "all", groupLabel: HUB_CLI_LABELS[tool] || tool, title: model, sub: "" };
  }

  function hubCliLoad(tool, rerender) {
    if (!HUB_CLI_LISTED[tool]) return Promise.resolve();
    var entry = hubCliModels[tool];
    if (entry && (entry.loading || entry.done)) return Promise.resolve();
    hubCliModels[tool] = { loading: true, done: false, models: null, error: "" };
    return api("/write/tool-models", { method: "POST", body: JSON.stringify({ tool: tool }) }).then(function (data) {
      var models = (data && data.models) || [];
      hubCliModels[tool] = { loading: false, done: true, models: models.length ? models : null, error: models.length ? "" : tool + " did not list any models. Leave the tool default or type a model name." };
      if (rerender) rerender();
    }).catch(function () {
      hubCliModels[tool] = { loading: false, done: true, models: null, error: "Murmur could not ask " + tool + " for its models. Leave the tool default or type a model name." };
      if (rerender) rerender();
    });
  }

  function hubCliForget() {
    Object.keys(hubCliModels).forEach(function (tool) {
      if (!hubCliModels[tool].loading && !hubCliModels[tool].models) delete hubCliModels[tool];
    });
  }

  function hubCliManualHtml(tool, selected, prefix) {
    var entry = hubCliModels[tool];
    var need = !HUB_CLI_LISTED[tool] || (entry && entry.done && !entry.loading && !entry.models);
    if (!need) return "";
    var label = HUB_CLI_LABELS[tool] || tool;
    var note = HUB_CLI_LISTED[tool] ? "Leave it empty to let " + tool + " pick." : "Leave it empty to let " + label + " pick its default model.";
    return '<div class="row cli-model-manual"><div class="row-text"><strong>' + (HUB_CLI_LISTED[tool] ? "Or type a model name" : "Model") + "</strong><span>" + esc(note) + '</span></div>' +
      '<input class="input" id="' + prefix + '-cli-manual" value="' + esc(selected || "") + '" placeholder="' + esc((HUB_CLI_STATIC[tool] || [])[0] || "Model name") + '" aria-label="Model in ' + esc(label) + '" autocomplete="off" /></div>';
  }

  function hubCliModelRowsHtml(tool, selected, query, freeOnly) {
    var q = String(query || "").trim().toLowerCase();
    var entry = hubCliModels[tool];
    var listed = Boolean(HUB_CLI_LISTED[tool]);
    var loading = listed && (!entry || entry.loading);
    var chosen = selected || "";
    var check = '<span class="ai-pick-check" aria-hidden="true">' + icon("check", 13) + "</span>";
    var html = "";
    if (!q && !freeOnly) {
      html += '<button type="button" class="cli-model-row' + (chosen ? "" : " is-on") + '" data-cli-model="" aria-pressed="' + (chosen ? "false" : "true") + '">' +
        '<span class="cli-model-main"><strong>Tool default</strong><span>Let ' + esc(tool) + " pick its own model</span></span>" + check + "</button>";
    }
    if (loading) return html + '<p class="cli-model-wait">Loading models from ' + esc(tool) + "…</p>";
    if (listed && entry.done && !entry.models) {
      return html + '<p class="ai-pick-empty">' + esc(entry.error || tool + " did not list any models.") + "</p>";
    }
    var rows = ((entry && entry.models) || HUB_CLI_STATIC[tool] || []).filter(function (model) {
      if (freeOnly && !hubCliModelFree(tool, model)) return false;
      if (!q) return true;
      return (model + " " + hubCliModelParts(tool, model).groupLabel).toLowerCase().indexOf(q) !== -1;
    });
    rows.sort(function (a, b) {
      var af = hubCliModelFree(tool, a) ? 0 : 1, bf = hubCliModelFree(tool, b) ? 0 : 1;
      if (af !== bf) return af - bf;
      var pa = hubCliModelParts(tool, a), pb = hubCliModelParts(tool, b);
      if (pa.groupLabel !== pb.groupLabel) return pa.groupLabel.localeCompare(pb.groupLabel);
      return a.localeCompare(b);
    });
    if (!rows.length) {
      if (q || freeOnly) html += '<p class="ai-pick-empty">' + (freeOnly ? "No free model here. Turn Free only off" : "No model matches that name") + (q && freeOnly ? " or try another search." : ".") + "</p>";
      return html;
    }
    var groups = [];
    var map = {};
    rows.forEach(function (model) {
      var part = hubCliModelParts(tool, model);
      if (!map[part.group]) { map[part.group] = { label: part.groupLabel, rows: [] }; groups.push(map[part.group]); }
      map[part.group].rows.push(model);
    });
    groups.forEach(function (group) {
      html += '<p class="cli-model-group">' + esc(group.label) + "</p>";
      group.rows.forEach(function (model) {
        var part = hubCliModelParts(tool, model);
        var on = chosen === model;
        html += '<button type="button" class="cli-model-row' + (on ? " is-on" : "") + '" data-cli-model="' + esc(model) + '" aria-pressed="' + (on ? "true" : "false") + '">' +
          '<span class="cli-model-main"><strong>' + esc(part.title) + (hubCliModelFree(tool, model) && part.title !== "Free model" ? hubFreeBadge() : "") + "</strong>" + (part.sub ? "<span>" + esc(part.sub) + "</span>" : "") + "</span>" + check + "</button>";
      });
    });
    return html;
  }

  function hubCliModelHtml(tool, selected, query, freeOnly, prefix) {
    var label = HUB_CLI_LABELS[tool] || tool;
    return (
      '<div class="cli-model-bar"><div class="filter-search cli-model-search">' + icon("search", 14) +
      '<input class="input" id="' + prefix + '-cli-search" type="search" value="' + esc(query || "") + '" placeholder="Search models in ' + esc(tool) + '" aria-label="Search models in ' + esc(label) + '" autocomplete="off" /></div>' +
      '<button type="button" class="btn btn-sm cli-free-btn' + (freeOnly ? " is-on" : "") + '" id="' + prefix + '-cli-free" aria-pressed="' + (freeOnly ? "true" : "false") + '">' + hubFreeBadge() + " Free only</button></div>" +
      '<div class="cli-model-list" id="' + prefix + '-cli-list" role="group" aria-label="Models in ' + esc(label) + '">' + hubCliModelRowsHtml(tool, selected, query, freeOnly) + "</div>" +
      hubCliManualHtml(tool, selected, prefix)
    );
  }
