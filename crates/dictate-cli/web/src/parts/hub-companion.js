  async function bootCompanion() {
    var page = document.getElementById("page");
    await Promise.allSettled([hubLoadSettings(true), hubLoadModels(true), hubLoadWriter(true)]);
    if (!hub.settings) throw new Error("Could not read the Murmur settings.");
    await companionSync();
    paintCompanion(page);
    murmurBoot(page);
  }

  function statusLine(prefs, state) {
    var label = !prefs.on ? "Hidden" : state && state.paused ? "Visible · Paused" : state && state.busy ? "Visible · Working" : "Visible · Ready";
    return '<span class="dot-state"><span class="dot ' + (prefs.on ? "is-ok" : "is-off") + '" aria-hidden="true"></span>' + label + "</span>";
  }

  function companionSlides(prefs) {
    return DOT_CHARACTERS.map(function (row) {
      var on = row[0] === prefs.character;
      return '<button type="button" class="dot-slide' + (on ? " is-front" : "") + '" data-character="' + esc(row[0]) + '" aria-pressed="' + (on ? "true" : "false") + '">' +
        '<span class="dot-card">' +
        '<span class="dot-plinth" aria-hidden="true"></span>' +
        '<img class="dot-mirror" src="/assets/dots/' + esc(row[0]) + '.png" alt="" aria-hidden="true" draggable="false" />' +
        '<span class="dot-mount" data-dot="' + esc(row[0]) + '"></span>' +
        '<span class="dot-slide-name">' + esc(row[1]) + "</span></span></button>";
    }).join("");
  }

  function companionPips(prefs) {
    return DOT_CHARACTERS.map(function (row) {
      var on = row[0] === prefs.character;
      return '<button type="button" class="show-pip" data-pick="' + esc(row[0]) + '" aria-label="Choose ' + esc(row[1]) + '" title="' + esc(row[1]) + '"' + (on ? ' aria-current="true"' : "") + ' style="--pip:' + esc(row[2]) + '"></button>';
    }).join("");
  }

  function companionShow(prefs, settings) {
    var current = dotCharacter(prefs.character);
    return (
      '<section class="dot-show" aria-label="Companion dot">' +
      '<div class="show-head"><span class="deck-kicker"><span class="dot ' + (prefs.on ? "is-ok" : "is-off") + '" id="companion-led" aria-hidden="true"></span>Murmur Dot</span>' +
      '<span id="companion-visible-state">' + statusLine(prefs) + "</span></div>" +
      '<div class="dot-stage">' +
      '<div class="dot-carousel" id="dot-carousel" role="group" aria-label="Choose a dot. Drag, scroll sideways or use the arrow keys. The dot in front is the one you choose." tabindex="0">' +
      '<div class="dot-track" id="dot-track">' + companionSlides(prefs) + "</div></div></div>" +
      '<div class="show-foot"><div class="show-current"><strong class="companion-stage-name" id="companion-stage-name">' + esc(current[1]) + '</strong><span>The dot in front is the one you chose.</span></div>' +
      '<div class="show-actions"><div class="show-pips" id="dot-pips" role="group" aria-label="Choose a dot">' + companionPips(prefs) + "</div>" +
      '<button type="button" class="btn btn-primary btn-sm" id="companion-toggle">' + (prefs.on ? "Hide Dot" : "Show Dot") + "</button></div></div>" +
      '<p class="companion-hint">The dot appears when you press a shortcut or Show Dot and starts listening right away. ' + esc(settings.command || "Ctrl+Alt+M") + ' opens Murmur listening; pause to send. While Murmur works, keep talking or type in its card to pause, stop or change the task. Double-click the dot to close it. It stays at the top and never takes focus.</p>' +
      "</section>"
    );
  }

  function paintCompanion(page) {
    var prefs = companionPrefs();
    var settings = hub.settings || {};
    var positions = COMPANION_POSITIONS.map(function (pair) { return [pair[0], "Top " + pair[1].toLowerCase()]; });
    page.innerHTML =
      pageHead("Murmur", "Your co-pilot on this computer. Type an order or talk from any app; Murmur sees the screen, acts in your apps and asks before anything you did not name.", null) +
      homeMurmurHtml(settings) +
      murmurConsoleHtml() +
      '<div id="murmur-live">' + murmurLiveHtml() + "</div>" +
      companionShow(prefs, settings) +
      section("Position", "where the dot rests above the desktop",
        '<div class="row"><div class="row-text"><strong>Screen edge</strong><span>The dot stays at the top and never takes focus from your app.</span></div>' +
        '<div class="seg" id="companion-position" role="group" aria-label="Dot position">' + choiceButtons(positions, prefs.position, "data-position") + "</div></div>") +
      section("Wake word", "one name before the order",
        '<div class="row"><div class="row-text"><strong>Wait for Hey Murmur</strong><span>When on, Murmur only answers orders that start with Hey Murmur or Olá Murmur. It still starts from the shortcut keys. Mic and speech stay on this computer.</span></div>' +
        '<div class="row-end"><button type="button" class="btn btn-sm" id="companion-wake-toggle" aria-pressed="' + (prefs.wake ? "true" : "false") + '">' + (prefs.wake ? "On" : "Off") + "</button></div></div>") +
      section("Live mode", "opt-in, off by default",
        switchRow("Start listening when Murmur opens", "live_mode", Boolean(settings.live_mode), "Opens the dot and listens as soon as Murmur starts. Nothing starts in the background while it is off. Say \"stop listening\" or double-click the dot to stop.")) +
      section("How it starts", null,
        '<ul class="steps-list">' +
        '<li><span class="step-mark">01</span><span><strong>Start listening</strong>Press ' + esc(settings.shortcut || "Ctrl+Alt+D") + ' to dictate or ' + esc(settings.command || "Ctrl+Alt+M") + ' to start Murmur listening in any app. The dot at the top says Listening.</span></li>' +
        '<li><span class="step-mark">02</span><span><strong>Speak, then pause</strong>Murmur waits through a short silence and sends the request by itself. The dot shows Generating and Acting while it works, then returns to Listening.</span></li>' +
        '<li><span class="step-mark">03</span><span><strong>Stop or close</strong>Double-click the dot or press Esc twice. You can also say "stop listening" or "desliga o murmur".</span></li></ul>');

    bindCompanion(page, prefs);
    bindMurmurConsole(page);
  }

  function companionPaintState(page, prefs) {
    var state = page.querySelector("#companion-visible-state");
    if (state) state.innerHTML = statusLine(prefs);
    var led = page.querySelector("#companion-led");
    if (led) led.className = "dot " + (prefs.on ? "is-ok" : "is-off");
    var toggle = page.querySelector("#companion-toggle");
    if (toggle) toggle.textContent = prefs.on ? "Hide Dot" : "Show Dot";
    var wake = page.querySelector("#companion-wake-toggle");
    if (wake) { wake.textContent = prefs.wake ? "On" : "Off"; wake.setAttribute("aria-pressed", prefs.wake ? "true" : "false"); }
    page.querySelectorAll("[data-position]").forEach(function (button) {
      button.setAttribute("aria-pressed", button.dataset.position === prefs.position ? "true" : "false");
    });
  }

  function bindCompanion(page, prefs) {
    var carousel = page.querySelector("#dot-carousel");
    var show = page.querySelector(".dot-show");
    var slides = Array.prototype.slice.call(page.querySelectorAll(".dot-slide"));
    var ids = DOT_CHARACTERS.map(function (row) { return row[0]; });
    var count = slides.length;
    var reduced = Boolean(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
    var current = Math.max(0, ids.indexOf(prefs.character));
    var front = current, pos = current, vel = 0, target = current;
    var raf = 0, lastTime = 0, drag = null, suppressClick = false, wheelAccum = 0;
    Dots.mount(page);

    function mod(value) { return ((value % count) + count) % count; }
    function delta(index, at) { return ((index - at + count / 2) % count + count) % count - count / 2; }
    function reactAt(index) {
      var mount = slides[index] && slides[index].querySelector(".dot-mount");
      if (mount && mount.__dot) mount.__dot.react("happy", 1100);
    }
    function setFront(index) {
      front = index;
      var id = ids[index];
      slides.forEach(function (slide, at) {
        slide.classList.toggle("is-front", at === index);
        slide.setAttribute("aria-pressed", at === index ? "true" : "false");
      });
      page.querySelectorAll("[data-pick]").forEach(function (pip) {
        if (pip.dataset.pick === id) pip.setAttribute("aria-current", "true");
        else pip.removeAttribute("aria-current");
      });
      var name = page.querySelector("#companion-stage-name");
      if (name) name.textContent = dotCharacter(id)[1];
    }
    function paint() {
      var rect = carousel.getBoundingClientRect();
      var span = Math.min(350, Math.max(235, rect.width * 0.36));
      var near = mod(Math.round(pos));
      if (near !== front) setFront(near);
      for (var index = 0; index < count; index += 1) {
        var slide = slides[index];
        var off = delta(index, pos);
        var ad = Math.abs(off);
        var angle = off * 44 * Math.PI / 180;
        var z = (Math.cos(angle) - 1) * span * 1.6;
        var depth = 950 / (950 - z);
        var x = Math.sin(angle) * span / depth;
        var hidden = ad > 2.68;
        var blur = ad > 0.55 ? Math.min(2.4, (ad - 0.55) * 1.7) : 0;
        var dim = 1 - Math.min(0.18, Math.max(0, ad - 0.55) * 0.115);
        var fade = ad > 2 ? Math.min(1, (ad - 2) / 0.68) : 0;
        slide.style.transform = "translate3d(" + x.toFixed(2) + "px,0px," + z.toFixed(2) + "px)";
        slide.style.opacity = (1 - fade).toFixed(3);
        slide.style.setProperty("--dof", blur.toFixed(2) + "px");
        slide.style.setProperty("--dim", dim.toFixed(3));
        slide.style.zIndex = String(100 - Math.round(ad * 10));
        slide.style.pointerEvents = hidden ? "none" : "";
        if (slide.__hidden !== hidden) {
          slide.__hidden = hidden;
          slide.tabIndex = hidden ? -1 : 0;
          slide.setAttribute("aria-hidden", hidden ? "true" : "false");
        }
      }
    }
    function settle() {
      var index = mod(Math.round(pos));
      if (index === current) return;
      current = index;
      var saved = companionPrefsSave(Object.assign(companionPrefs(), { character: ids[index] }));
      companionApply(saved);
      reactAt(index);
    }
    function frame(now) {
      raf = 0;
      if (!carousel.isConnected) return;
      if (!lastTime) lastTime = now;
      var dt = Math.min(0.032, Math.max(0.001, (now - lastTime) / 1000));
      lastTime = now;
      if (!drag) {
        var force = -165 * (pos - target) - 21 * vel;
        vel += force * dt;
        pos += vel * dt;
        if (Math.abs(pos - target) < 0.0015 && Math.abs(vel) < 0.012) {
          pos = target;
          vel = 0;
          paint();
          settle();
          return;
        }
      }
      paint();
      raf = requestAnimationFrame(frame);
    }
    function kick() {
      if (raf || reduced) return;
      lastTime = 0;
      raf = requestAnimationFrame(frame);
    }
    function jump(next) {
      target = next;
      if (reduced) {
        pos = target;
        vel = 0;
        paint();
        settle();
        return;
      }
      kick();
    }
    function step(direction) { jump(Math.round(target) + direction); }
    function goTo(index) {
      var base = Math.round(target);
      var diff = mod(index - mod(base));
      if (diff > count / 2) diff -= count;
      if (!diff) {
        reactAt(mod(base));
        return;
      }
      jump(base + diff);
    }
    function dragMove(event) {
      if (!drag || event.pointerId !== drag.id) return;
      var dx = event.clientX - drag.x;
      if (!drag.moved && Math.abs(dx) > 5) {
        drag.moved = true;
        carousel.classList.add("is-dragging");
        kick();
      }
      if (!drag.moved) return;
      var rect = carousel.getBoundingClientRect();
      var perItem = Math.max(130, Math.min(220, rect.width * 0.21));
      var now = performance.now();
      var next = drag.pos - dx / perItem;
      if (!reduced && now > drag.lastT) vel = (next - pos) / Math.max(1, now - drag.lastT) * 1000;
      pos = next;
      drag.lastT = now;
      paint();
    }
    function dragEnd(event) {
      if (!drag || event.pointerId !== drag.id) return;
      var moved = drag.moved;
      var idle = performance.now() - drag.lastT;
      drag = null;
      carousel.classList.remove("is-dragging");
      window.removeEventListener("pointermove", dragMove);
      window.removeEventListener("pointerup", dragEnd);
      window.removeEventListener("pointercancel", dragEnd);
      if (!moved) return;
      suppressClick = true;
      setTimeout(function () { suppressClick = false; }, 0);
      var hint = idle > 90 ? 0 : Math.max(-1, Math.min(1, vel * 0.11));
      jump(Math.round(pos + hint));
    }

    carousel.addEventListener("pointerdown", function (event) {
      if (event.pointerType === "mouse" && event.button !== 0) return;
      vel = 0;
      drag = { id: event.pointerId, x: event.clientX, pos: pos, moved: false, lastT: performance.now() };
      window.addEventListener("pointermove", dragMove);
      window.addEventListener("pointerup", dragEnd);
      window.addEventListener("pointercancel", dragEnd);
      kick();
    });
    carousel.addEventListener("wheel", function (event) {
      if (Math.abs(event.deltaX) <= Math.abs(event.deltaY)) return;
      event.preventDefault();
      wheelAccum += event.deltaX;
      if (Math.abs(wheelAccum) < 70) return;
      var direction = wheelAccum > 0 ? 1 : -1;
      wheelAccum = 0;
      step(direction);
    }, { passive: false });
    show.addEventListener("keydown", function (event) {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      step(event.key === "ArrowRight" ? 1 : -1);
    });
    if (window.ResizeObserver) {
      var observer = new ResizeObserver(function () {
        if (!carousel.isConnected) { observer.disconnect(); return; }
        paint();
      });
      observer.observe(carousel);
    }
    setFront(current);
    paint();

    page.onclick = function (event) {
      if (suppressClick) return;
      if (murmurClick(event, page)) return;
      var slide = event.target.closest(".dot-slide");
      if (slide) {
        var at = slides.indexOf(slide);
        if (at >= 0) goTo(at);
        return;
      }
      var pip = event.target.closest("[data-pick]");
      if (pip) {
        var pick = ids.indexOf(pip.dataset.pick);
        if (pick >= 0) goTo(pick);
        return;
      }
      var position = event.target.closest("[data-position]");
      if (position) {
        var moved = companionPrefsSave(Object.assign(companionPrefs(), { position: position.dataset.position }));
        companionApply(moved);
        companionPaintState(page, moved);
        return;
      }
      if (event.target.closest("#companion-wake-toggle")) {
        var now = companionPrefs();
        var next = companionPrefsSave(Object.assign(now, { wake: !now.wake }));
        companionPaintState(page, next);
        return;
      }
      if (event.target.closest("#companion-toggle")) {
        var now = companionPrefs();
        var next = companionPrefsSave(Object.assign(now, { on: !now.on }));
        companionApply(next);
        companionPaintState(page, next);
      }
    };
    bindSwitches(page);
  }
