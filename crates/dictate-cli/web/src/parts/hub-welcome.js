  var welcome = {
    step: 0,
    choice: "dictate",
    language: "en",
    model: "parakeet",
    murmur: "local",
    localModel: "writer",
    serverProvider: "ollama",
    serverModel: "",
    serverBase: "",
    cliCommand: "claude",
    cliModel: "",
    cliQuery: "",
    cliFree: false,
    provider: "openai",
    apiModel: "",
    apiKey: "",
    apiBase: "",
    aiQuery: "",
    localQuery: "",
    micState: "idle",
    heard: false,
    tried: false,
    note: "",
    readiness: null
  };
  var welcomeMic = null;
  var welcomeKeysBound = false;
  var welcomeDiscoverBusy = false;

  function welcomeStopMic() {
    if (!welcomeMic) return;
    try {
      welcomeMic.raf && cancelAnimationFrame(welcomeMic.raf);
      welcomeMic.tracks.forEach(function (track) { track.stop(); });
      welcomeMic.ctx && welcomeMic.ctx.close();
    } catch (error) {
      void error;
    }
    welcomeMic = null;
  }

  async function bootWelcome() {
    var page = document.getElementById("page");
    welcomeStopMic();
    welcomeDiscoverBusy = false;
    var loaded = await Promise.allSettled([hubLoadSettings(true), hubLoadModels(true), hubLoadWriter(true), hubDiscover(), api("/doctor")]);
    welcome.readiness = loaded[4].status === "fulfilled" ? loaded[4].value : null;
    if (hub.settings) {
      var system = String(navigator.language || "").slice(0, 2).toLowerCase();
      welcome.language = LANGUAGES.some(function (pair) { return pair[0] === system; }) ? system : (hub.settings.from || "en");
      if (hub.settings.stt) welcome.model = hub.settings.stt;
      var provider = hub.settings.writer_provider || "";
      var writer = hub.writer || {};
      if (hub.settings.writer && provider && provider !== "local") {
        if (provider === "cli") {
          welcome.murmur = "cli";
          welcome.cliCommand = hub.settings.writer_command || "claude";
          welcome.cliModel = HUB_CLI_TOOLS.indexOf(String(welcome.cliCommand).trim()) !== -1 ? (hub.settings.writer_model || "") : "";
          welcome.cliQuery = "";
          welcome.cliFree = false;
        } else if (provider === "ollama" || provider === "lmstudio" || provider === "localai") {
          welcome.murmur = "server";
          welcome.serverProvider = provider;
          welcome.serverModel = hub.settings.writer_model || "";
          welcome.serverBase = hub.settings.writer_base_url || "";
        } else {
          welcome.murmur = "api";
          welcome.provider = provider;
          welcome.apiModel = hub.settings.writer_model || "";
          welcome.apiBase = hub.settings.writer_base_url || "";
        }
      } else if (hub.settings.writer && writer.active) {
        welcome.localModel = writer.active;
      }
    }
    if (!welcome.apiModel) welcome.apiModel = hubProviderModels(welcome.provider)[0] || "";
    paintWelcome(page);
  }

  function welcomeKeepFocus(page, keep) {
    if (!keep || !keep.dataset) return false;
    var keys = ["welcomePick", "welcomeChoice", "welcomeLocalModel", "welcomeProvider", "welcomeApiModel", "welcomeServerModel", "welcomeCli", "cliModel"];
    for (var index = 0; index < keys.length; index += 1) {
      var value = keep.dataset[keys[index]];
      if (!value) continue;
      var attr = "data-" + keys[index].replace(/[A-Z]/g, function (letter) { return "-" + letter.toLowerCase(); });
      var nodes = page.querySelectorAll("[" + attr + "]");
      for (var other = 0; other < nodes.length; other += 1) {
        if (nodes[other].dataset[keys[index]] === value) {
          nodes[other].focus({ preventScroll: true });
          return true;
        }
      }
    }
    return false;
  }

  function paintWelcome(page) {
    welcomeStopMic();
    var keep = page.contains(document.activeElement) ? document.activeElement : null;
    var step = welcomeStep();
    var main = page.querySelector(".welcome-main");
    var scroller = page.querySelector(".welcome-scroll");
    var scrollTop = main && main.dataset.step === step && scroller ? scroller.scrollTop : 0;
    var steps = welcomeSteps();
    var title = welcomeTitles(step);
    var last = welcome.step >= steps.length - 1;
    page.innerHTML =
      '<div class="welcome">' +
      '<header class="welcome-top">' +
      '<span class="welcome-brand"><img src="/assets/logo.png" width="26" height="26" alt="" aria-hidden="true" /><span>murmur<b>.</b></span></span>' +
      welcomeProgress(steps, welcome.step) +
      (last ? "<span></span>" : '<button type="button" class="welcome-skip" id="welcome-skip">Skip setup</button>') +
      "</header>" +
      '<div class="welcome-scroll"><main class="welcome-main" data-step="' + esc(step) + '">' +
      '<p class="welcome-step">Step ' + (welcome.step + 1) + " of " + steps.length + "</p>" +
      '<header class="welcome-head"><h1 tabindex="-1" id="welcome-title">' + esc(title[0]) + "</h1><p>" + esc(title[1]) + "</p></header>" +
      '<div class="welcome-body">' + welcomeBody(step) + "</div></main></div>" +
      (last ? "" : '<footer class="welcome-foot"><div class="welcome-foot-in">' +
        (welcome.step > 0 ? '<button type="button" class="btn" id="welcome-back">Back</button>' : "<span></span>") +
        '<span class="welcome-hint" aria-hidden="true">Press Enter</span>' +
        '<button type="button" class="btn btn-primary" id="welcome-next">' + (step === "murmur" ? "Save and continue" : "Continue") + icon("arrow", 14) + "</button></div></footer>") +
      "</div>";
    bindWelcome(page, step);
    Dots.mount(page);
    var nextScroller = page.querySelector(".welcome-scroll");
    if (nextScroller) nextScroller.scrollTop = scrollTop;
    if (!welcomeKeepFocus(page, keep)) {
      var heading = page.querySelector("#welcome-title");
      if (heading) heading.focus({ preventScroll: true });
    }
  }

  function welcomeFilterLocal(page) {
    var input = page.querySelector("#welcome-local-search");
    var rows = Array.prototype.slice.call(page.querySelectorAll("#welcome-local-rows .model-row"));
    if (!input || !rows.length) return;
    var query = input.value.trim().toLowerCase();
    var shown = 0;
    rows.forEach(function (row) {
      var hit = !query || (row.dataset.modelSearch || "").indexOf(query) !== -1;
      row.hidden = !hit;
      if (hit) shown += 1;
    });
    var empty = page.querySelector("#welcome-local-empty");
    if (empty) empty.hidden = shown > 0;
  }

  function bindWelcome(page, step) {
    page.querySelectorAll("[data-welcome-choice]").forEach(function (button) {
      button.addEventListener("click", function () {
        if (step === "choose") welcome.choice = button.dataset.welcomeChoice;
        else if (step === "model") welcome.model = button.dataset.welcomeChoice;
        welcome.note = "";
        paintWelcome(page);
      });
    });
    page.querySelectorAll("[data-welcome-local-model]").forEach(function (button) {
      button.addEventListener("click", function () { welcome.localModel = button.dataset.welcomeLocalModel; welcome.note = ""; paintWelcome(page); });
    });
    page.querySelectorAll("[data-welcome-api-model]").forEach(function (button) {
      button.addEventListener("click", function () { welcome.apiModel = button.dataset.welcomeApiModel; welcome.note = ""; paintWelcome(page); });
    });
    page.querySelectorAll("[data-welcome-server-model]").forEach(function (button) {
      button.addEventListener("click", function () {
        welcome.serverProvider = button.dataset.welcomeServerProvider;
        welcome.serverBase = button.dataset.welcomeServerBase;
        welcome.serverModel = button.dataset.welcomeServerModel;
        welcome.note = "";
        paintWelcome(page);
      });
    });
    bindAiPick(page, "welcome-ai-search", "data-welcome-pick", welcomePickKey, function (key) {
      welcome.note = "";
      if (key === "local") {
        welcome.murmur = "local";
      } else if (key.indexOf("server:") === 0) {
        var server = key.slice(7);
        if (welcome.serverProvider !== server) { welcome.serverBase = ""; welcome.serverModel = ""; }
        welcome.murmur = "server";
        welcome.serverProvider = server;
        hubDiscover().then(function () {
          if (hub.route === "welcome" && welcomeStep() === "murmur" && welcome.murmur === "server" && welcome.serverProvider === server) paintWelcome(page);
        });
      } else if (key.indexOf("cli:") === 0) {
        welcome.murmur = "cli";
        var nextCommand = key === "cli:other" ? "" : key.slice(4);
        if (welcome.cliCommand !== nextCommand) { welcome.cliModel = ""; welcome.cliQuery = ""; welcome.cliFree = false; }
        welcome.cliCommand = nextCommand;
      } else {
        var picked = hubProvider(key);
        welcome.murmur = "api";
        if (welcome.provider !== key) { welcome.apiKey = ""; welcome.apiModel = (picked && (picked.models || [])[0]) || ""; }
        welcome.provider = key;
        if (!welcome.apiModel) welcome.apiModel = hubProviderModels(key)[0] || "";
      }
      paintWelcome(page);
      if (key === "cli:other") {
        var commandInput = page.querySelector("#welcome-cli-command");
        if (commandInput) commandInput.focus();
      }
    }, function (value) { welcome.aiQuery = value; });
    var localSearch = page.querySelector("#welcome-local-search");
    if (localSearch) localSearch.addEventListener("input", function () { welcome.localQuery = localSearch.value; welcomeFilterLocal(page); });
    var discover = page.querySelector("#welcome-discover");
    if (discover) discover.addEventListener("click", async function () {
      welcomeDiscoverBusy = true;
      hubCliForget();
      paintWelcome(page);
      await hubDiscover();
      welcomeDiscoverBusy = false;
      if (hub.route === "welcome") paintWelcome(page);
    });
    var language = page.querySelector("#welcome-language");
    if (language) language.addEventListener("change", function () { welcome.language = language.value; });
    function field(selector, apply) {
      var node = page.querySelector(selector);
      if (!node) return;
      ["input", "change"].forEach(function (name) { node.addEventListener(name, function () { apply(node.value); }); });
    }
    field("#welcome-cli-command", function (value) { welcome.cliCommand = value; });
    field("#welcome-server-model", function (value) { welcome.serverModel = value; });
    field("#welcome-api-model", function (value) {
      welcome.apiModel = value;
      page.querySelectorAll("[data-welcome-api-model]").forEach(function (button) {
        button.setAttribute("aria-pressed", button.dataset.welcomeApiModel === value.trim() ? "true" : "false");
      });
    });
    field("#welcome-api-key", function (value) { welcome.apiKey = value; });
    field("#welcome-api-base", function (value) { welcome.apiBase = value; });
    var serverProvider = page.querySelector("#welcome-server-provider");
    if (serverProvider) serverProvider.addEventListener("change", function () {
      welcome.serverProvider = serverProvider.value;
      welcome.serverBase = "";
      welcome.note = "";
      var key = "server:" + welcome.serverProvider;
      page.querySelectorAll("[data-welcome-pick]").forEach(function (row) {
        var on = row.dataset.welcomePick === key;
        row.classList.toggle("is-on", on);
        row.setAttribute("aria-pressed", on ? "true" : "false");
      });
    });
    var micTest = page.querySelector("#welcome-mic-test");
    if (micTest) micTest.addEventListener("click", function () {
      if (welcome.micState === "listening") {
        welcomeStopMic();
        welcome.micState = "idle";
        welcome.heard = false;
        paintWelcome(page);
        return;
      }
      welcomeStartMic(page);
    });
    var skip = page.querySelector("#welcome-skip");
    if (skip) skip.addEventListener("click", async function () {
      skip.disabled = true;
      try {
        await saveSettings({ onboarding_done: true });
        hub.settings = Object.assign(hub.settings || {}, { onboarding_done: true });
        location.hash = "#/home";
      } catch (error) {
        reportError(error);
        skip.disabled = false;
      }
    });
    var back = page.querySelector("#welcome-back");
    if (back) back.addEventListener("click", function () { welcome.step = Math.max(0, welcome.step - 1); paintWelcome(page); });
    var next = page.querySelector("#welcome-next");
    if (next) next.addEventListener("click", async function () {
      next.disabled = true;
      try {
        await welcomeNext(page, step);
      } catch (error) {
        reportError(error);
        next.disabled = false;
      }
    });
    var demo = page.querySelector("#welcome-demo");
    if (demo) demo.addEventListener("click", async function () {
      var box = page.querySelector("#welcome-demo-result");
      demo.disabled = true;
      demo.textContent = "Running the demo…";
      try {
        var answer = await api("/demo", { method: "POST", body: JSON.stringify({}) });
        if (box) box.innerHTML = '<p class="welcome-note">' + esc(String((answer && answer.text) || "")).replace(/\n/g, "<br>") + "</p>";
      } catch (error) {
        if (box) box.innerHTML = '<p class="welcome-note welcome-error" role="alert">' + esc(errorText(error, "The demo did not run.")) + "</p>";
      } finally {
        demo.disabled = false;
        demo.textContent = "Try the demo";
      }
    });
    var tryIt = page.querySelector("#welcome-try");
    if (tryIt) tryIt.addEventListener("click", function () {
      welcome.tried = true;
      hubInvoke("show_island", { listen: true }).catch(reportError);
      paintWelcome(page);
    });
    var finish = page.querySelector("#welcome-finish");
    if (finish) finish.addEventListener("click", async function () {
      finish.disabled = true;
      try {
        await saveSettings({ onboarding_done: true });
        hub.settings = Object.assign(hub.settings || {}, { onboarding_done: true });
        location.hash = "#/home";
      } catch (error) {
        reportError(error);
        finish.disabled = false;
      }
    });
    if (!welcomeKeysBound) {
      welcomeKeysBound = true;
      document.addEventListener("keydown", function (event) {
        if (hub.route !== "welcome" || event.key !== "Enter") return;
        var tag = event.target && event.target.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || tag === "BUTTON" || tag === "A") return;
        var action = document.getElementById("welcome-next") || document.getElementById("welcome-finish");
        if (action && !action.disabled) {
          event.preventDefault();
          action.click();
        }
      });
    }
    welcomeFilterLocal(page);
    bindWelcomeCli(page, step);
    welcomeRefresh(page, step);
  }

  async function welcomeStartMic(page) {
    welcomeStopMic();
    welcome.micState = "listening";
    welcome.heard = false;
    paintWelcome(page);
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
      welcome.micState = "unsupported";
      paintWelcome(page);
      return;
    }
    try {
      var stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (error) {
      welcome.micState = "denied";
      paintWelcome(page);
      return;
    }
    var AudioContextClass = window.AudioContext || window.webkitAudioContext;
    if (!AudioContextClass) {
      stream.getTracks().forEach(function (track) { track.stop(); });
      welcome.micState = "unsupported";
      paintWelcome(page);
      return;
    }
    var ctx = new AudioContextClass();
    var source = ctx.createMediaStreamSource(stream);
    var analyser = ctx.createAnalyser();
    analyser.fftSize = 512;
    source.connect(analyser);
    var data = new Uint8Array(analyser.fftSize);
    welcomeMic = { ctx: ctx, tracks: stream.getTracks(), raf: 0 };
    function tick() {
      if (!welcomeMic) return;
      analyser.getByteTimeDomainData(data);
      var peak = 0;
      for (var index = 0; index < data.length; index += 1) peak = Math.max(peak, Math.abs(data[index] - 128) / 128);
      if (peak > 0.04) welcome.heard = true;
      var bar = document.getElementById("welcome-level-bar");
      if (bar) bar.style.inlineSize = Math.round(Math.min(1, peak * 3) * 100) + "%";
      var message = document.getElementById("welcome-mic-message");
      if (message && welcome.heard) message.textContent = "I can hear you. That is perfect.";
      var button = page.querySelector("#welcome-mic-test");
      if (button && welcome.heard) button.classList.add("is-heard");
      welcomeMic.raf = requestAnimationFrame(tick);
    }
    tick();
  }
