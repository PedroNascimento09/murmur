  async function bootPrivacy() {
    var page = document.getElementById("page");
    await hubLoadSettings(true);
    var rows = [
      ["Your voice", "In local mode the voice model runs on this computer. Audio is not sent anywhere."],
      ["Your words", "Dictations, notes and history stay in the data folder on this computer."],
      ["Your screen", "Screen memory is off by default. A screen question captures only the front window, pauses for password managers and security prompts, and sends the image only to the provider you picked."],
      ["AI Writer", "With a local model nothing leaves this computer. With a cloud provider, only the text you send goes to that provider."],
      ["Updates", "Checking for a new version is the only automatic call outside this computer. It carries no audio and no words."],
      ["Telemetry", "None. Ever."]
    ];
    page.innerHTML =
      '<section class="page-section" aria-labelledby="privacy-title">' +
      '<header class="page-head"><div><p class="page-kicker">Privacy</p><h1 id="privacy-title">What leaves your computer</h1>' +
      '<p class="page-lede">In local mode nothing leaves this computer. Murmur has no telemetry and no account.</p></div></header>' +
      '<div class="rows">' +
      rows.map(function (row) {
        return '<div class="row"><div class="row-text"><strong>' + esc(row[0]) + "</strong><span>" + esc(row[1]) + "</span></div></div>";
      }).join("") +
      "</div>" +
      '<p class="note">Checks run on this computer write readiness.json in the data folder with no keys, audio or typed text (murmur doctor).</p>' +
      "</section>";
    Dots.mount(page);
  }
