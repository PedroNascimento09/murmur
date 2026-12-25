  function homeStateHtml(settings) {
    var history = hub.history || [];
    var last = history[0];
    var engine = settings.engine === "echo" ? "Echo (no speech model)" : "";
    var mic = settings.microphone ? settings.microphone : "system default";
    var lastText = last ? String(last.text || "") : "";
    var lastLine = last ? (lastText.length > 60 ? lastText.slice(0, 60) + "…" : lastText) : "No dictation yet";
    var failure = (hub.writer && hub.writer.error) || "";
    function row(label, value) {
      return '<div class="home-state-row"><span class="micro">' + esc(label) + "</span><span>" + esc(value) + "</span></div>";
    }
    return (
      '<section class="setup-card" aria-label="What is running"><div class="setup-main"><strong>What is running</strong>' +
      row("Speech", friendlyStt()) + (engine ? row("Engine", engine) : "") + row("Microphone", mic) + row("Last dictation", lastLine) +
      (failure ? '<div class="home-state-row"><span class="micro">Problem</span><span>' + esc(failure) + "</span></div>" : "") +
      "</div></section>"
    );
  }
