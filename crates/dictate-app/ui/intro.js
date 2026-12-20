(function () {
  "use strict";

  function currentWindow() {
    var tauri = window.__TAURI__ && window.__TAURI__.window;
    if (tauri && tauri.getCurrentWindow) return tauri.getCurrentWindow();
    var internals = window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.getCurrentWindow;
    return internals ? internals() : null;
  }

  document.addEventListener("click", function (event) {
    var button = event.target.closest("[data-act]");
    if (!button) return;
    var win = currentWindow();
    if (!win) return;
    if (button.dataset.act === "tb-min") win.minimize();
    if (button.dataset.act === "tb-max") win.toggleMaximize();
    if (button.dataset.act === "tb-close") win.close();
  });

  var phrases = ["Starting…", "Loading the engine…", "Waking the models…"];
  var el = document.getElementById("phrase");
  var index = 0;
  if (el && !window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    setInterval(function () {
      index = (index + 1) % phrases.length;
      el.textContent = phrases[index];
    }, 2200);
    setTimeout(function () {
      el.textContent = "Still starting…";
    }, 6000);
  }
})();
