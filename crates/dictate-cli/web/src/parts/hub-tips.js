  function hubShowTip(observation) {
    if (!observation || !observation.message) return;
    if (hub.settings && hub.settings.show_tips === false) return;
    hubInvoke("overlay_show", {
      scene: { seconds: 15, tip: true, note: { title: "Murmur tip", lines: [String(observation.message)], persist: false } }
    }).catch(function () {});
  }

  function hubWatchTips() {
    if (!window.__TAURI__ && !window.__TAURI_INTERNALS__) return;
    async function loop() {
      for (;;) {
        try {
          var response = await fetch("/eyes/events", { headers: { "x-dictate-token": token } });
          if (!response.ok || !response.body) throw new Error("tips unavailable");
          var reader = response.body.getReader(), decoder = new TextDecoder(), buffer = "";
          for (;;) {
            var chunk = await reader.read();
            if (chunk.done) break;
            buffer += decoder.decode(chunk.value, { stream: true });
            var lines = buffer.split("\n");
            buffer = lines.pop();
            for (var index = 0; index < lines.length; index += 1) {
              var line = lines[index].trim();
              if (line.indexOf("data:") !== 0) continue;
              var event = null;
              try { event = JSON.parse(line.slice(5)); } catch (error) { continue; }
              if (event && event.observation) hubShowTip(event.observation);
            }
          }
        } catch (error) {
          void error;
        }
        await new Promise(function (resolve) { setTimeout(resolve, 3000); });
      }
    }
    loop();
  }
