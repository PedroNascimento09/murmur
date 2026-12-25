  var DOT_CONFIG = {
    blue: {},
    lime: {},
    coral: {},
    lilac: {},
    mint: { mood: "sleepy" },
    yellow: {},
    pink: {},
    rose: {},
    snow: {},
    jade: {},
    peach: {}
  };

  class Mascot {
    constructor(host, name) {
      var cfg = DOT_CONFIG[name];
      if (!cfg) throw new Error("Unknown dot");
      this.host = host;
      this.baseMood = cfg.mood || "neutral";
      this.mood = this.baseMood;
      host.classList.add("mascot");
      host.dataset.mood = this.mood;
      var breath = document.createElement("div");
      breath.className = "mascot-breath";
      var img = document.createElement("img");
      img.src = "/assets/dots/" + name + ".png";
      img.alt = "";
      img.draggable = false;
      breath.appendChild(img);
      host.appendChild(breath);
    }
    setMood(mood) {
      if (this.baseMood === mood) return;
      this.baseMood = this.mood = mood;
      this.host.dataset.mood = mood;
    }
    react(mood, ms) {
      clearTimeout(this._t);
      this.mood = mood;
      delete this.host.dataset.mood;
      void this.host.offsetWidth;
      this.host.dataset.mood = mood;
      this._t = setTimeout(() => {
        this.mood = this.baseMood;
        this.host.dataset.mood = this.baseMood;
      }, ms || 1500);
    }
    destroy() {
      clearTimeout(this._t);
      this.host.replaceChildren();
      this.host.classList.remove("mascot");
      delete this.host.dataset.mood;
    }
  }

  var Dots = { create: (host, name) => new Mascot(host, name) };

  var COMPANION_POSITIONS = [["left", "Left"], ["center", "Centre"], ["right", "Right"]];
  function companionPositionValue(value) {
    return COMPANION_POSITIONS.some(function (pair) { return pair[0] === value; }) ? value : "center";
  }
  function companionPrefs() {
    var prefs = { on: false, character: "blue", position: "center", wake: false };
    try {
      var raw = JSON.parse(localStorage.getItem("murmur.companion") || "{}");
      if (raw && typeof raw === "object") {
        if (raw.on === true) prefs.on = true;
        if (DOT_CONFIG[raw.character]) prefs.character = raw.character;
        prefs.position = companionPositionValue(raw.position);
        if (raw.wake === true) prefs.wake = true;
      }
    } catch (error) { void error; }
    return prefs;
  }
  function companionPrefsSave(prefs) {
    var clean = { on: prefs.on === true, character: DOT_CONFIG[prefs.character] ? prefs.character : "blue", position: companionPositionValue(prefs.position), wake: prefs.wake === true };
    try { localStorage.setItem("murmur.companion", JSON.stringify(clean)); } catch (error) { void error; }
    return clean;
  }
