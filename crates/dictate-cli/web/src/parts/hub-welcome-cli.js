  function welcomeCliRebuild(page) {
    var wrap = page.querySelector("#welcome-cli-wrap");
    var command = (welcome.cliCommand || "").trim();
    if (!wrap || HUB_CLI_TOOLS.indexOf(command) === -1) return;
    var search = page.querySelector("#welcome-cli-search");
    var hadFocus = Boolean(search && document.activeElement === search);
    wrap.innerHTML = '<p class="cli-models-title">Model in <strong>' + esc(HUB_CLI_LABELS[command] || command) + "</strong></p>" + hubCliModelHtml(command, welcome.cliModel || "", welcome.cliQuery || "", Boolean(welcome.cliFree), "welcome");
    if (hadFocus) {
      var next = page.querySelector("#welcome-cli-search");
      if (next) { next.focus(); next.setSelectionRange(next.value.length, next.value.length); }
    }
  }

  function bindWelcomeCli(page, step) {
    var cliWrap = page.querySelector("#welcome-cli-wrap");
    if (cliWrap) {
      cliWrap.addEventListener("click", function (event) {
        var button = event.target && event.target.closest ? event.target.closest("[data-cli-model], #welcome-cli-free") : null;
        if (!button || !cliWrap.contains(button)) return;
        var command = (welcome.cliCommand || "").trim();
        if (button.id === "welcome-cli-free") {
          welcome.cliFree = !welcome.cliFree;
          button.classList.toggle("is-on", welcome.cliFree);
          button.setAttribute("aria-pressed", welcome.cliFree ? "true" : "false");
          var list = page.querySelector("#welcome-cli-list");
          if (list) list.innerHTML = hubCliModelRowsHtml(command, welcome.cliModel || "", welcome.cliQuery || "", welcome.cliFree);
          return;
        }
        welcome.cliModel = button.dataset.cliModel || "";
        welcome.note = "";
        paintWelcome(page);
      });
      cliWrap.addEventListener("input", function (event) {
        var target = event.target;
        if (!target || !target.id) return;
        var command = (welcome.cliCommand || "").trim();
        if (target.id === "welcome-cli-search") {
          welcome.cliQuery = target.value;
          var list = page.querySelector("#welcome-cli-list");
          if (list) list.innerHTML = hubCliModelRowsHtml(command, welcome.cliModel || "", welcome.cliQuery, Boolean(welcome.cliFree));
        } else if (target.id === "welcome-cli-manual") {
          welcome.cliModel = target.value.trim();
          page.querySelectorAll("#welcome-cli-list [data-cli-model]").forEach(function (row) {
            var on = (row.dataset.cliModel || "") === welcome.cliModel;
            row.classList.toggle("is-on", on);
            row.setAttribute("aria-pressed", on ? "true" : "false");
          });
        }
      });
    }
    if (step === "murmur" && welcome.murmur === "cli") {
      var cliTool = (welcome.cliCommand || "").trim();
      if (HUB_CLI_TOOLS.indexOf(cliTool) !== -1) {
        hubCliLoad(cliTool, function () {
          if (hub.route !== "welcome" || (welcome.cliCommand || "").trim() !== cliTool) return;
          if (document.getElementById("welcome-cli-wrap")) welcomeCliRebuild(page);
        });
      }
    }
  }
