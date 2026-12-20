  function bindIntel(page) {
    function collect() {
      var body = {};
      page.querySelectorAll("[data-intel-field]").forEach(function (field) {
        body[field.dataset.intelField] = field.value;
      });
      page.querySelectorAll("[data-intel-flag]").forEach(function (flag) {
        body[flag.dataset.intelFlag] = flag.checked;
      });
      return body;
    }
    function mark(text) {
      var state = page.querySelector("#intel-state");
      if (state) state.textContent = text;
    }
    var save = page.querySelector("#intel-save");
    if (save) save.addEventListener("click", async function () {
      try {
        hub.intel = await api("/intelligence", { method: "POST", body: JSON.stringify(collect()) });
        paintPost(page);
        var state = page.querySelector("#intel-state");
        if (state) state.textContent = "Saved.";
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-intel-local-model]", async function (button) {
      try {
        hub.intel = await api("/intelligence", {
          method: "POST",
          body: JSON.stringify({
            mode: "auto",
            cleanup_llm: true,
            local_url: button.dataset.intelLocalBase || "",
            local_model: button.dataset.intelLocalModel || ""
          })
        });
        paintPost(page);
      } catch (error) { reportError(error); }
    });
    var discover = page.querySelector("#intel-discover-refresh");
    if (discover) discover.addEventListener("click", async function () {
      intelDiscoverBusy = true;
      paintPost(page);
      try {
        intelDiscover = await api("/intelligence/discover", { fresh: true });
      } catch (error) { reportError(error); }
      intelDiscoverBusy = false;
      if (hub.route === "post") paintPost(page);
    });
    var provider = page.querySelector('[data-intel-field="provider"]');
    if (provider) provider.addEventListener("change", function () {
      var providers = (hub.intel && hub.intel.providers) || [];
      var picked = providers.filter(function (row) { return row.name === provider.value; })[0];
      var hints = page.querySelector("#intel-model-hints");
      if (hints) hints.innerHTML = ((picked && picked.models) || []).map(function (model) { return '<option value="' + esc(model) + '"></option>'; }).join("");
      var model = page.querySelector('[data-intel-field="model"]');
      if (model) model.placeholder = (picked && picked.models && picked.models[0]) || "Provider model name";
    });
    var test = page.querySelector("#intel-test");
    if (test) test.addEventListener("click", async function () {
      test.disabled = true;
      try {
        var reply = await api("/intelligence/test", { method: "POST", body: "{}" });
        var text = reply && (reply.reply || reply.answer || reply.text || reply.message);
        var note = page.querySelector("#intel-test-note");
        if (note) {
          var info = reply && reply.fallback && reply.reason ? "Model skipped: " + reply.reason : reply && reply.engine && reply.engine !== "deterministic" ? "Written by " + (reply.model || reply.provider || reply.engine) + "." : "";
          note.textContent = (text ? String(text) : "The cleanup answered.") + (info ? " " + info : "");
          note.hidden = false;
        }
      } catch (error) { reportError(error); }
      test.disabled = false;
    });
    bindChoice(page, "[data-key-store]", async function (button) {
      var name = button.dataset.keyStore;
      var input = page.querySelector('[data-intel-key="' + CSS.escape(name) + '"]');
      var key = input ? input.value.trim() : "";
      if (!key) { mark("Paste a key first."); return; }
      hub.intel = await api("/intelligence/key", { method: "POST", body: JSON.stringify({ provider: name, key: key }) });
      paintPost(page);
    });
    bindChoice(page, "[data-key-delete]", async function (button) {
      hub.intel = await api("/intelligence/key/delete", { method: "POST", body: JSON.stringify({ provider: button.dataset.keyDelete }) });
      paintPost(page);
    });
  }

  function bindVocab(page) {
    function mark(text) {
      var state = page.querySelector("#post-vocab-state");
      if (state) state.textContent = text;
    }
    var add = page.querySelector("#post-vocab-add");
    if (add) add.addEventListener("click", async function () {
      var kind = page.querySelector("#post-vocab-kind").value;
      var wrong = page.querySelector("#post-vocab-wrong").value.trim();
      var right = page.querySelector("#post-vocab-right").value.trim();
      if (!wrong || !right) { mark("Fill in heard and written text."); return; }
      try {
        var reply = await api("/vocabulary", { method: "POST", body: JSON.stringify({ kind: kind, wrong: wrong, right: right }) });
        if (reply && typeof reply === "object" && !reply.error) hub.vocab = reply;
        paintPost(page);
      } catch (error) { reportError(error); }
    });
    bindChoice(page, "[data-vocab-drop]", async function (button) {
      var parts = button.dataset.vocabDrop.split(":");
      var kind = parts.shift();
      var wrong = parts.join(":");
      var kindName = { terms: "term", abbreviations: "abbreviation", snippets: "snippet" }[kind] || kind;
      var reply = await api("/vocabulary/delete", { method: "POST", body: JSON.stringify({ kind: kindName, wrong: wrong }) });
      if (reply && typeof reply === "object" && !reply.error) hub.vocab = reply;
      paintPost(page);
    });
  }
