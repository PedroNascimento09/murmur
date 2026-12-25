  var postTab = "rules";
  var intelDiscover = null;
  var intelDiscoverBusy = false;

  async function bootPost() {
    var page = document.getElementById("page");
    // The local server search can wait on three network probes. Paint the page
    // first and fill the list when the search answers.
    api("/intelligence/discover", { fresh: true }).then(function (value) {
      intelDiscover = value || null;
      var active = document.activeElement;
      var typing = active && page && page.contains(active) && /INPUT|TEXTAREA|SELECT/.test(active.tagName);
      if (hub.route === "post" && hub.settings && !typing) paintPost(page);
    }).catch(function () { return null; });
    var results = await Promise.allSettled([
      hubLoadSettings(true),
      hubLoadIntel(true),
      api("/vocabulary").then(function (value) { hub.vocab = value || {}; })
    ]);
    if (!hub.settings) throw results[0].reason;
    paintPost(page);
  }

  function tonePreview(style) {
    if (style === "casual") return "could we meet tomorrow at ten";
    if (style === "excited") return "Could we meet tomorrow at ten!";
    return "Could we meet tomorrow at ten.";
  }

  function rulesPanel(settings, fillers) {
    var style = settings.style || "";
    return (
      '<div class="rules-grid">' +
      '<div class="rules-left">' +
      switchRow("Remove filler words", "remove_fillers", settings.remove_fillers !== false, "Drop the ums, ahs and repeated hesitations.") +
      switchRow("Fix punctuation & casing", "apply_corrections", settings.apply_corrections !== false, "Close sentences and repair common slips.") +
      switchRow("Preserve code & technical terms", "preserve_technical", Boolean(settings.preserve_technical), "Keep identifiers, commands and file names intact.") +
      '<div class="fillers"><div class="fillers-head"><strong>Extra filler words</strong><span>Dropped beside the built-in hesitations.</span></div>' +
      '<div class="filler-list" id="post-fillers">' +
      (fillers.length ? fillers.map(function (word) { return '<span class="filler-tag">' + esc(word) + '<button type="button" data-drop-filler="' + esc(word) + '" aria-label="Remove ' + esc(word) + '">' + icon("close", 10) + "</button></span>"; }).join("") : '<span class="muted small">None yet.</span>') +
      '</div><div class="field-row"><input class="input input-sm" id="post-filler-input" placeholder="Add a word" aria-label="Add a filler word" /><button type="button" class="btn btn-sm" id="post-filler-add">Add</button></div></div></div>' +
      '<aside class="diff-panel" aria-label="Live preview">' +
      '<div class="diff-head"><b>Live Preview</b><span class="diff-tone" data-tone-label>' + esc(hubToneInfo(style).label) + '</span><button type="button" class="btn btn-sm" data-tone-open>Change tone</button></div>' +
      '<div class="diff-body">' +
      '<div class="diff-block diff-in"><span class="diff-label">Input</span><p><mark>um so</mark> could we meet tomorrow at ten</p></div>' +
      '<span class="diff-arrow" aria-hidden="true">↓</span>' +
      '<div class="diff-block diff-out"><span class="diff-label">Output</span><p data-tone-out>' + esc(tonePreview(style)) + "</p></div></div></aside></div>"
    );
  }

  function paintPost(page) {
    var settings = hub.settings || {};
    var fillers = settings.fillers || [];
    var tabs = [["rules", "Rules"], ["phrases", "Words"], ["model", "Smart rewrite"]];
    page.innerHTML =
      pageHead("Cleanup", "Clean up your words after you speak. Turn things off if you want your words exactly as spoken.", null) +
      tabStrip(tabs, postTab, "data-post-tab") +
      '<div class="tab-panel" data-post-panel="rules"' + (postTab === "rules" ? "" : " hidden") + ">" + rulesPanel(settings, fillers) + "</div>" +
      '<div class="tab-panel" data-post-panel="phrases"' + (postTab === "phrases" ? "" : " hidden") + ">" +
      section("Saved phrases", "say the cue, Murmur types the full text", renderSnippets(settings.snippets || {})) +
      section("Vocabulary", "names and terms spelled your way", renderVocab()) +
      "</div>" +
      '<div class="tab-panel" data-post-panel="model"' + (postTab === "model" ? "" : " hidden") + ">" +
      intelRouting() + intelEndpoint() + intelKeys() +
      "</div>";

    bindPost(page);
    hub.toneChanged = function () { paintPost(page); if (postTab === "rules") { var head = page.querySelector(".diff-head"); if (head) head.classList.add("is-flash"); } };
  }

  function intelSettings() {
    return (hub.intel && hub.intel.settings) || {};
  }

  function intelOptions(pairs, current) {
    return pairs.map(function (pair) {
      return '<option value="' + pair[0] + '"' + (current === pair[0] ? " selected" : "") + ">" + pair[1] + "</option>";
    }).join("");
  }

  function intelDiscoverHtml() {
    var servers = (intelDiscover && intelDiscover.servers) || [];
    var list = servers.length
      ? servers.map(function (server) {
          var models = server.models || [];
          var picks = models.length
            ? '<div class="writer-picks">' + models.slice(0, 12).map(function (model) {
                return '<button type="button" class="btn btn-sm" data-intel-local-model="' + esc(model) + '" data-intel-local-base="' + esc(server.base) + '">Use ' + esc(model) + "</button>";
              }).join("") + "</div>"
            : '<p class="empty">' + esc(server.label) + " answered, but it has no models yet.</p>";
          return '<div class="row"><div class="row-text"><strong>' + esc(server.label) + ' found</strong><span>' + esc(server.base) + "</span></div></div>" + picks;
        }).join("")
      : '<p class="empty">No local server answered on this computer. Start Ollama, LM Studio or LocalAI, then search again.</p>';
    return '<div class="row"><div class="row-text"><strong>AI on this computer</strong><span>Pick a local model for cleanup. It runs here, so the text never leaves this computer.</span></div>' +
      '<button type="button" class="btn btn-sm" id="intel-discover-refresh"' + (intelDiscoverBusy ? " disabled" : "") + ">" + (intelDiscoverBusy ? "Searching…" : "Search again") + "</button></div>" + list;
  }

  function intelRouting() {
    var settings = intelSettings();
    return section("Cleanup model", "optional",
      intelDiscoverHtml() +
      '<div class="row"><div class="row-text"><strong>Mode</strong></div><select class="input select" data-intel-field="mode" aria-label="Cleanup mode">' + intelOptions([["off", "Off"], ["auto", "Auto"], ["local", "On this computer"], ["cloud", "Cloud"]], settings.mode) + "</select></div>" +
      '<div class="row"><div class="row-text"><strong>Cleanup level</strong></div><select class="input select" data-intel-field="clean" aria-label="Cleanup level">' + intelOptions([["original", "Keep the words"], ["light", "Light"], ["intelligent", "Medium"]], settings.clean) + "</select></div>" +
      '<p class="note">Say "scratch that", "never mind" or "esquece isso" and Murmur drops the retracted words at every level.</p>' +
      '<div class="row"><div class="row-text"><strong>Model cleanup & cloud</strong><span>Allow a model to rewrite text, and cloud requests when a provider is set.</span></div><div class="row-end">' +
      '<label class="switch"><input type="checkbox" data-intel-flag="cleanup_llm"' + (settings.cleanup_llm ? " checked" : "") + ' aria-label="Use model for cleanup" /><span class="switch-track"></span><span>Model</span></label>' +
      '<label class="switch"><input type="checkbox" data-intel-flag="allow_cloud"' + (settings.allow_cloud ? " checked" : "") + ' aria-label="Allow cloud requests" /><span class="switch-track"></span><span>Cloud</span></label></div></div>' +
      (hub.intel && hub.intel.error ? '<p class="note note-bad">' + esc(hub.intel.error) + "</p>" : "") +
      '<div class="actions-row" style="padding-block:8px"><button type="button" class="btn btn-sm btn-primary" id="intel-save">Save</button><button type="button" class="btn btn-sm" id="intel-test">Test</button><span class="row-val" id="intel-state"></span></div>' +
      '<p class="row-val" id="intel-test-note" hidden></p>');
  }

  function intelEndpoint() {
    var settings = intelSettings();
    var providers = (hub.intel && hub.intel.providers) || [];
    var provider = settings.provider || "";
    var picked = providers.filter(function (row) { return row.name === provider; })[0] || {};
    var hints = picked.models || [];
    return (
      '<details class="adv"><summary>Endpoint &amp; prompt<span class="adv-state">' + esc(settings.provider || "none") + "</span></summary>" +
      '<div class="adv-body"><div class="field-grid">' +
      '<label class="field"><span>Provider</span><select class="input select" data-intel-field="provider"><option value=""' + (provider === "" ? " selected" : "") + ">None</option>" +
      providers.map(function (row) { return '<option value="' + esc(row.name) + '"' + (provider === row.name ? " selected" : "") + ">" + esc(row.label || row.name) + "</option>"; }).join("") +
      "</select></label>" +
      '<label class="field"><span>Model</span><input class="input" data-intel-field="model" list="intel-model-hints" value="' + esc(settings.model || "") + '" placeholder="' + esc(hints[0] || "Provider model name") + '" /></label>' +
      '<label class="field"><span>Base URL</span><input class="input" data-intel-field="base_url" value="' + esc(settings.base_url || "") + '" placeholder="https://…" /></label>' +
      '<label class="field"><span>Local server URL</span><input class="input" data-intel-field="local_url" value="' + esc(settings.local_url || "") + '" placeholder="http://127.0.0.1:…" /></label>' +
      '<label class="field"><span>Local model</span><input class="input" data-intel-field="local_model" value="' + esc(settings.local_model || "") + '" placeholder="Model name" /></label>' +
      '</div><label class="field"><span>System prompt</span><textarea class="input textarea" rows="2" data-intel-field="prompt" placeholder="Optional: how the cleanup should write">' + esc(settings.prompt || "") + '</textarea></label><datalist id="intel-model-hints">' + hints.map(function (model) { return '<option value="' + esc(model) + '"></option>'; }).join("") + "</datalist></div></details>"
    );
  }

  function intelKeys() {
    var providers = (hub.intel && hub.intel.providers) || [];
    var stored = providers.filter(function (row) { return row.key; }).length;
    var rows = providers.map(function (row) {
      return (
        '<div class="provider-row"><div class="provider-text"><strong>' + esc(row.label || row.name) + "</strong><span>" +
        (row.key ? "stored" : "no key") + "</span></div>" +
        '<input class="input" type="password" data-intel-key="' + esc(row.name) + '" placeholder="Paste key" autocomplete="off" aria-label="' + esc(row.label || row.name) + ' key" />' +
        '<button type="button" class="btn btn-sm" data-key-store="' + esc(row.name) + '">Store</button>' +
        (row.key ? '<button type="button" class="btn btn-sm btn-ghost" data-key-delete="' + esc(row.name) + '">Forget</button>' : "") +
        "</div>"
      );
    }).join("");
    return (
      '<details class="adv"><summary>API keys<span class="adv-state">' + (providers.length ? stored + " of " + providers.length + " stored" : "no providers listed") + "</span></summary>" +
      '<div class="adv-body">' + (providers.length ? '<div class="providers">' + rows + "</div>" : '<p class="empty">No cloud providers are listed on this computer.</p>') +
      '<p class="note">Keys are protected by Windows for your account and never leave this computer. A key goes only to the provider you ask Murmur to use.</p></div></details>'
    );
  }

  function renderSnippets(snippets) {
    var keys = Object.keys(snippets);
    var rows = keys.map(function (cue) {
      return (
        '<div class="snippet-row"><input class="input" data-snippet-cue="' + esc(cue) + '" value="' + esc(cue) + '" aria-label="Cue" />' +
        '<textarea class="input textarea" rows="2" data-snippet-text="' + esc(cue) + '" aria-label="Text typed">' + esc(snippets[cue]) + "</textarea>" +
        '<button type="button" class="btn btn-sm btn-ghost" data-snippet-drop="' + esc(cue) + '" aria-label="Remove phrase">' + icon("trash", 13) + "</button></div>"
      );
    }).join("");
    return (
      '<div class="snippets" id="post-snippets">' + (rows || '<p class="empty">No saved phrases yet. Add a cue like “my address” and the text Murmur should type.</p>') + "</div>" +
      '<div class="field-row add-bar"><input class="input input-sm" id="post-snippet-cue" placeholder="Cue, e.g. my address" aria-label="Cue" /><input class="input input-sm" id="post-snippet-text" placeholder="Text to type" aria-label="Text to type" />' +
      '<button type="button" class="btn btn-sm btn-primary" id="post-snippet-add">Add</button><button type="button" class="btn btn-sm" id="post-snippet-save">Save phrases</button></div>'
    );
  }

  function renderVocab() {
    var vocab = hub.vocab || {};
    var groups = [
      ["terms", "Terms", "a name Murmur mishears, like “jason” → “JSON”"],
      ["abbreviations", "Abbreviations", "an abbreviation like “a p i” → “API”"],
      ["snippets", "Short phrases", "a short phrase like “on my way” → “On my way, be there in five.”"]
    ];
    var body = groups.map(function (group) {
      var map = vocab[group[0]] || {};
      var keys = Object.keys(map);
      var rows = keys.length
        ? '<span class="vt-head">Heard as</span><span class="vt-head"></span><span class="vt-head">Written as</span><span class="vt-head"></span>' +
          keys.map(function (wrong) {
            return '<span class="vocab-wrong vt-from">' + esc(wrong) + '</span><span class="vt-arrow">→</span><span class="vt-to">' + esc(map[wrong]) +
              '</span><button type="button" class="icon-btn" data-vocab-drop="' + esc(group[0]) + ":" + esc(wrong) + '" aria-label="Remove ' + esc(wrong) + '">' + icon("trash", 13) + "</button>";
          }).join("")
        : '<p class="vocab-empty">None yet. Add ' + esc(group[2]) + ".</p>";
      return '<div class="vocab-group"><strong>' + esc(group[1]) + '</strong><div class="vocab-table">' + rows + "</div></div>";
    }).join("");
    return (
      '<div id="post-vocab">' + body + "</div>" +
      '<div class="field-row add-bar"><select class="input input-sm select" id="post-vocab-kind" aria-label="Kind"><option value="term">Term</option><option value="abbreviation">Abbreviation</option><option value="snippet">Short phrase</option></select>' +
      '<input class="input input-sm" id="post-vocab-wrong" placeholder="Heard as" aria-label="Heard as" /><input class="input input-sm" id="post-vocab-right" placeholder="Write as" aria-label="Write as" />' +
      '<button type="button" class="btn btn-sm btn-primary" id="post-vocab-add">Add</button><span class="row-val" id="post-vocab-state"></span></div>'
    );
  }

  function bindPost(page) {
    bindSwitches(page);
    bindSnippets(page);
    bindIntel(page);
    bindVocab(page);
    bindFillers(page);
    bindChoice(page, "[data-post-tab]", function (button) {
      postTab = button.dataset.postTab;
      showTabPanel(page, "data-post-tab", "data-post-panel", postTab);
    });
    bindTabKeys(page, "data-post-tab");
  }

  function bindFillers(page) {
    function save(list) {
      return saveSettings({ fillers: list }).then(function () { paintPost(page); }).catch(reportError);
    }
    bindChoice(page, "[data-drop-filler]", function (button) {
      var current = (hub.settings.fillers || []).filter(function (word) { return word !== button.dataset.dropFiller; });
      return save(current);
    });
    var add = page.querySelector("#post-filler-add");
    var input = page.querySelector("#post-filler-input");
    if (add && input) {
      add.addEventListener("click", function () {
        var word = input.value.trim();
        if (!word) return;
        save((hub.settings.fillers || []).concat([word]));
      });
    }
  }

  function bindSnippets(page) {
    function collect() {
      var map = {};
      page.querySelectorAll("[data-snippet-cue]").forEach(function (cueInput) {
        var old = cueInput.dataset.snippetCue;
        var text = page.querySelector('[data-snippet-text="' + CSS.escape(old) + '"]');
        var cue = cueInput.value.trim();
        var value = text ? text.value.trim() : "";
        if (cue && value) map[cue.toLowerCase()] = value;
      });
      return map;
    }
    function persist(map) {
      return api("/snippets", { method: "POST", body: JSON.stringify({ snippets: map }) }).then(function (saved) {
        if (hub.settings && saved) hub.settings.snippets = saved.snippets || map;
        paintPost(page);
      }).catch(reportError);
    }
    var save = page.querySelector("#post-snippet-save");
    if (save) save.addEventListener("click", function () { persist(collect()); });
    bindChoice(page, "[data-snippet-drop]", function (button) {
      var map = collect();
      delete map[button.dataset.snippetDrop];
      return persist(map);
    });
    var addBtn = page.querySelector("#post-snippet-add");
    var cue = page.querySelector("#post-snippet-cue");
    var text = page.querySelector("#post-snippet-text");
    if (addBtn && cue && text) addBtn.addEventListener("click", function () {
      var name = cue.value.trim(), value = text.value.trim();
      if (!name || !value) return;
      var map = collect();
      map[name.toLowerCase()] = value;
      persist(map);
    });
  }
