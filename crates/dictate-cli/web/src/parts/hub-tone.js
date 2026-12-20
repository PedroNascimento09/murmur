  var toneReturnFocus = null;

  function toneDialogMarkup() {
    return (
      '<div class="modal" id="tone-modal" hidden>' +
      '<div class="modal-backdrop" data-tone-close></div>' +
      '<div class="modal-dialog" role="dialog" aria-modal="true" aria-labelledby="tone-title">' +
      '<div class="modal-head"><div><h2 id="tone-title">Tone</h2>' +
      "<p>Sets how each dictation ends. Pick the voice you want in your text.</p></div>" +
      '<button type="button" class="modal-close" data-tone-close aria-label="Close tone picker">' + icon("close", 14) + "</button></div>" +
      '<div class="modal-body"><div class="tone-list" id="tone-cards" role="group" aria-label="Tone"></div></div>' +
      '<div class="modal-foot"><span id="tone-current"></span><button type="button" class="btn btn-sm" data-tone-close>Done</button></div></div></div>'
    );
  }

  function toneCurrent() {
    return String((hub.settings && hub.settings.style) || "");
  }

  function toneOption(id, label, desc, example, selected) {
    return (
      '<button type="button" class="tone-option"' + (id === "tone-clear" ? ' id="tone-clear"' : "") + ' data-tone-pick="' + esc(id === "tone-clear" ? "" : id) + '" aria-pressed="' + (selected ? "true" : "false") + '">' +
      '<span class="tone-radio" aria-hidden="true"></span>' +
      '<span class="tone-option-main"><strong>' + esc(label) + "</strong><span>" + esc(desc) + "</span></span>" +
      '<span class="tone-option-example">' + esc(example) + "</span></button>"
    );
  }

  function paintTonePicker() {
    var cards = document.getElementById("tone-cards");
    if (!cards) return;
    var current = toneCurrent();
    cards.innerHTML = toneOption("tone-clear", "As spoken", "No tone is applied. Words arrive as you said them.", "No tone", current === "") +
      HUB_TONES.map(function (row) {
        return toneOption(row[0], row[1], row[2], row[3], row[0] === current);
      }).join("");
    var note = document.getElementById("tone-current");
    if (note) note.textContent = current ? "Active: " + hubToneInfo(current).label : "No tone is active.";
    paintToneTriggers(document);
  }

  function paintToneTriggers(root) {
    var info = hubToneInfo(toneCurrent());
    (root || document).querySelectorAll("[data-tone-label]").forEach(function (node) { node.textContent = info.label; });
    (root || document).querySelectorAll("[data-tone-example]").forEach(function (node) { node.textContent = info.example; });
    (root || document).querySelectorAll(".tone-trigger").forEach(function (node) {
      node.setAttribute("aria-label", "Tone: " + info.label + ". Change tone");
    });
  }

  function openTonePicker() {
    var modal = document.getElementById("tone-modal");
    if (!modal) return;
    toneReturnFocus = document.activeElement;
    paintTonePicker();
    modal.hidden = false;
    var selected = modal.querySelector('.tone-option[aria-pressed="true"]') || modal.querySelector(".tone-option");
    if (selected) selected.focus();
  }

  function closeTonePicker() {
    var modal = document.getElementById("tone-modal");
    if (!modal || modal.hidden) return;
    modal.hidden = true;
    if (toneReturnFocus && document.contains(toneReturnFocus) && toneReturnFocus.focus) toneReturnFocus.focus();
    toneReturnFocus = null;
  }

  async function chooseTone(style) {
    try {
      var result = await api("/style", { method: "POST", body: JSON.stringify({ style: style || "" }) });
      if (hub.settings) hub.settings.style = (result && result.style) || "";
      paintTonePicker();
      closeTonePicker();
      if (typeof hub.toneChanged === "function") hub.toneChanged();
    } catch (error) {
      reportError(error);
    }
  }

  function bootTonePicker() {
    if (document.getElementById("tone-modal")) return;
    var host = document.createElement("div");
    host.innerHTML = toneDialogMarkup();
    document.body.appendChild(host.firstChild);
    document.addEventListener("click", function (event) {
      var pick = event.target.closest("[data-tone-pick]");
      if (pick) { event.preventDefault(); chooseTone(pick.dataset.tonePick); return; }
      if (event.target.closest("[data-tone-close]")) { closeTonePicker(); return; }
      var open = event.target.closest("[data-tone-open]");
      if (open) { event.preventDefault(); openTonePicker(); }
    });
    document.addEventListener("keydown", function (event) {
      var modal = document.getElementById("tone-modal");
      if (event.key === "Escape" && modal && !modal.hidden) { event.stopPropagation(); closeTonePicker(); }
    });
    paintToneTriggers(document);
  }
