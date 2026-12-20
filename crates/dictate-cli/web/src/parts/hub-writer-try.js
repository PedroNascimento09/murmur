  function bindWriterTry(page) {
    var go = page.querySelector("#writer-try-go");
    var insert = page.querySelector("#writer-try-insert");
    var input = page.querySelector("#writer-try-input");
    var out = page.querySelector("#writer-try-out");
    var stateNote = page.querySelector("#writer-try-state");
    async function runTry() {
      var text = input ? input.value.trim() : "";
      if (!text) return;
      if (out) { out.textContent = "Writing…"; out.dataset.empty = "1"; }
      if (stateNote) stateNote.textContent = "";
      if (insert) insert.disabled = false;
      var needsConfirm = false;
      go.disabled = true;
      try {
        var response = await fetch("/write", { method: "POST", headers: { "x-dictate-token": token, "content-type": "application/json" }, body: JSON.stringify({ text: text }) });
        if (!response.ok) throw await failureOf(response, "Murmur did not answer.");
        var reader = response.body.getReader(), decoder = new TextDecoder(), buffer = "", made = "", final = "";
        for (;;) {
          var chunk = await reader.read();
          if (chunk.done) break;
          buffer += decoder.decode(chunk.value, { stream: true });
          var lines = buffer.split("\n");
          buffer = lines.pop();
          for (var index = 0; index < lines.length; index += 1) {
            var line = lines[index].trim();
            if (line.indexOf("data:") !== 0) continue;
            var event = JSON.parse(line.slice(5));
            if (event.token) { made += event.token; if (out) out.textContent = made; }
            if (event.text) { final = event.text; if (out && !made) out.textContent = final; }
            if (event.confirm) { final = event.confirm; needsConfirm = true; if (out) out.textContent = final; }
            if (event.preparing || event.step) { if (out && !made && !final) out.textContent = event.preparing || event.step; }
            if (event.error) throw new Error(event.error);
          }
        }
        if (out && !made) out.textContent = final || "No words came back.";
        if (needsConfirm) {
          if (stateNote) stateNote.textContent = "AI Writer is waiting for your OK in the island popup.";
          if (insert) insert.disabled = true;
        }
      } catch (error) {
        if (out) out.textContent = (error && error.message) || "That did not work.";
      }
      go.disabled = false;
    }
    if (go) go.addEventListener("click", runTry);
    if (insert) insert.addEventListener("click", async function () {
      var text = out ? out.textContent.trim() : "";
      if (!text) return;
      try {
        await api("/insert", { method: "POST", body: JSON.stringify({ text: text }) });
        if (stateNote) stateNote.textContent = "Inserted at the cursor.";
      } catch (error) { reportError(error); }
    });
    var copyOut = page.querySelector("#writer-try-copy");
    if (copyOut) copyOut.addEventListener("click", function () {
      var text = out ? out.textContent.trim() : "";
      if (text) copyText(text);
    });
  }
