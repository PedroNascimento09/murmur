  var notesSelected = "";
  var noteSaveTimer = 0;
  var noteSavePending = false;

  async function bootNotes() {
    var page = document.getElementById("page");
    try {
      var value = await api("/notes");
      hub.notes = value || { notes: [] };
    } catch (error) {
      hub.notes = { notes: [] };
      reportError(error);
    }
    var list = (hub.notes && hub.notes.notes) || [];
    if (notesSelected && !list.some(function (note) { return note.id === notesSelected; })) notesSelected = "";
    if (!notesSelected && list.length) notesSelected = list[0].id;
    paintNotes(page);
  }

  function noteTime(note) { return Math.floor(new Date(note.at).getTime() / 1000) || Number(note.at || 0); }
  function noteWords(text) { var trimmed = String(text || "").trim(); return trimmed ? trimmed.split(/\s+/).length : 0; }
  function noteLines(text) { return String(text || "").split(/\r?\n/).length; }
  function noteTitle(text) { return String(text || "").split(/\r?\n/)[0] || ""; }
  function noteBody(text) { return String(text || "").split(/\r?\n/).slice(1).join("\n"); }
  function noteText(title, body) {
    var head = String(title || "").trim();
    var rest = String(body || "");
    if (head && rest.trim()) return head + "\n" + rest;
    return head || rest;
  }
  function noteMarkdown(note) { return "## " + stamp(noteTime(note)) + "\n\n" + String(note.text || "").trim() + "\n"; }
  function pinId() { try { return localStorage.getItem("murmur.pinNote") || ""; } catch (error) { return ""; } }
  function setPin(id) { try { if (id) localStorage.setItem("murmur.pinNote", id); else localStorage.removeItem("murmur.pinNote"); } catch (error) { void error; } }
  function pinnedNote() { var id = pinId(); return id ? (((hub.notes && hub.notes.notes) || []).filter(function (note) { return note.id === id; })[0] || null) : null; }

  function noteMeta(note) {
    var words = noteWords(note.text);
    return (pinId() === note.id ? '<b class="pin-mark">pinned</b>' : "") + esc(stamp(noteTime(note))) + " · " + words + (words === 1 ? " word" : " words");
  }

  function noteMenu(note, refresh) {
    var pinned = pinId() === note.id;
    return [
      { label: pinned ? "Unpin from Home" : "Pin to Home", run: function () { setPin(pinned ? "" : note.id); refresh(); } },
      { label: "Copy Markdown", run: function () { copyText(noteMarkdown(note)); } },
      {
        label: "Duplicate",
        run: function () {
          api("/notes", { method: "POST", body: JSON.stringify({ text: note.text }) }).then(function (reply) {
            hub.notes = reply && reply.notes ? reply.notes : { notes: [] };
            if (reply && reply.note && reply.note.id) notesSelected = reply.note.id;
            refresh();
          }).catch(reportError);
        }
      },
      null,
      {
        label: "Delete",
        danger: true,
        run: function () {
          api("/notes/delete", { method: "POST", body: JSON.stringify({ id: note.id }) }).then(function (reply) {
            clearTimeout(noteSaveTimer);
            noteSaveTimer = 0;
            noteSavePending = false;
            hub.notes = reply && Array.isArray(reply.notes) ? reply : { notes: [] };
            if (pinId() === note.id) setPin("");
            if (notesSelected === note.id) notesSelected = (hub.notes.notes[0] && hub.notes.notes[0].id) || "";
            refresh();
          }).catch(reportError);
        }
      }
    ];
  }

  function noteItem(note, index) {
    return (
      '<button type="button" class="note-item" data-note-open="' + esc(note.id) + '" aria-current="' + (notesSelected === note.id ? "true" : "false") + '">' +
      '<b class="note-no">' + String(index + 1).padStart(2, "0") + "</b><strong>" + esc(noteTitle(note.text) || "Empty note") + "</strong><span>" + noteMeta(note) + "</span></button>"
    );
  }

  function notesEditor(note) {
    var pinned = note ? pinId() === note.id : false;
    var title = note ? noteTitle(note.text) : "";
    var body = note ? noteBody(note.text) : "";
    var words = note ? noteWords(note.text) : 0;
    var buttons = note
      ? '<div class="note-toolbar-actions">' +
        '<button type="button" class="btn btn-sm" data-note-copy>' + icon("copy", 12) + " Copy</button>" +
        '<button type="button" class="btn btn-sm' + (pinned ? " is-on" : "") + '" data-note-pin>' + icon("star", 12) + (pinned ? " Unpin" : " Pin") + "</button>" +
        '<button type="button" class="btn btn-sm btn-danger btn-ghost" data-note-drop>' + icon("trash", 12) + " Delete</button></div>"
      : "";
    var right = note
      ? '<span class="note-saved" id="note-saved">Saved</span>'
      : '<button type="button" class="btn btn-sm btn-primary" id="note-add">Save note</button>';
    return (
      '<div class="note-toolbar"><input class="note-title" id="note-title" type="text" placeholder="Note title" aria-label="Note title" value="' + esc(title) + '" />' + buttons + "</div>" +
      '<textarea class="note-area" id="note-area" placeholder="Write a note…" aria-label="Note body">' + esc(body) + "</textarea>" +
      '<div class="note-status"><span id="note-count">' + words + (words === 1 ? " word" : " words") + '</span><span class="spacer"></span>' + right + "</div>"
    );
  }

  function notesPageMarkup() {
    var notes = (hub.notes && hub.notes.notes) || [];
    var selected = notes.filter(function (note) { return note.id === notesSelected; })[0] || null;
    if (!selected) notesSelected = "";
    if (!notes.length) {
      return pageHead("Notes", "A quick place to write things down. Everything stays on this computer.", null) +
        '<div class="notes-first" id="notes-view"><div class="notes-first-head"><strong>Write your first note</strong><span>Type a title and your text, then press Save note. You can change it later.</span></div>' +
        '<section class="note-editor" id="note-editor">' + notesEditor(null) + "</section></div>";
    }
    var head = '<div class="notes-index-head"><span>' + notes.length + (notes.length === 1 ? " note" : " notes") + '</span><button type="button" class="note-new-btn" id="note-new">+ New</button></div>';
    var list = '<div class="note-list" id="note-list">' + notes.map(noteItem).join("") + "</div>";
    return pageHead("Notes", "A quick place to write things down. Everything stays on this computer.", null) + '<div class="notes-split" id="notes-view"><aside class="notes-index">' + head + list + '</aside><section class="note-editor" id="note-editor">' + notesEditor(selected) + "</section></div>";
  }

  function paintNotes(page) {
    page.innerHTML = notesPageMarkup();
    bindNotes(page);
  }

  function repaintNotes(page) {
    if (hub.route === "notes") paintNotes(page);
  }

  function bindNotes(page) {
    var view = page.querySelector("#notes-view");
    if (!view) return;
    function refresh() { paintNotes(page); }
    var titleInput = view.querySelector("#note-title");
    var bodyInput = view.querySelector("#note-area");
    var counter = view.querySelector("#note-count");
    var saved = view.querySelector("#note-saved");
    function currentText() { return noteText(titleInput ? titleInput.value : "", bodyInput ? bodyInput.value : ""); }
    function updateCount() {
      if (!counter) return;
      var words = noteWords(currentText());
      counter.textContent = words + (words === 1 ? " word" : " words");
    }
    async function saveSelected() {
      var id = notesSelected;
      var text = currentText().trim();
      if (!id || !text) return;
      noteSavePending = false;
      var reply = await api("/notes/edit", { method: "POST", body: JSON.stringify({ id: id, text: text }) });
      var updated = reply && reply.note;
      if (!updated) return;
      hub.notes = reply.notes && Array.isArray(reply.notes.notes) ? reply.notes : hub.notes;
      var list = (hub.notes && hub.notes.notes) || [];
      var index = list.findIndex(function (note) { return note.id === updated.id; });
      if (index !== -1) list[index] = Object.assign({}, list[index], { text: updated.text });
      var item = page.querySelector('[data-note-open="' + CSS.escape(updated.id) + '"]');
      if (item && index !== -1) item.outerHTML = noteItem(list[index], index);
      if (saved) saved.textContent = "Saved";
    }
    function saveFailed(error) {
      reportError(error);
      if (saved) saved.textContent = "Not saved";
    }
    function queueSave() {
      noteSavePending = true;
      if (saved) saved.textContent = "Saving…";
      clearTimeout(noteSaveTimer);
      noteSaveTimer = setTimeout(function () {
        noteSaveTimer = 0;
        saveSelected().catch(saveFailed);
      }, 600);
    }
    if (titleInput && bodyInput) {
      titleInput.addEventListener("input", function () { updateCount(); queueSave(); });
      bodyInput.addEventListener("input", function () { updateCount(); queueSave(); });
    }
    view.addEventListener("focusout", function () {
      if (!noteSavePending) return;
      clearTimeout(noteSaveTimer);
      noteSaveTimer = 0;
      saveSelected().catch(saveFailed);
    });
    async function flushSave() {
      clearTimeout(noteSaveTimer);
      noteSaveTimer = 0;
      if (!notesSelected || !noteSavePending) return;
      try { await saveSelected(); } catch (error) { saveFailed(error); }
    }
    var add = view.querySelector("#note-add");
    if (add) add.addEventListener("click", async function () {
      var text = currentText().trim();
      if (!text) { if (saved) saved.textContent = "Write something first."; reportError(new Error("Write a title or a sentence, then press Save note.")); return; }
      try {
        var reply = await api("/notes", { method: "POST", body: JSON.stringify({ text: text }) });
        hub.notes = reply && reply.notes ? reply.notes : { notes: [] };
        notesSelected = (reply && reply.note && reply.note.id) || "";
        noteSavePending = false;
        refresh();
      } catch (error) { reportError(error); }
    });
    var fresh = view.querySelector("#note-new");
    if (fresh) fresh.addEventListener("click", async function () {
      await flushSave();
      notesSelected = "";
      refresh();
      var area = page.querySelector("#note-title");
      if (area) area.focus();
    });
    var list = view.querySelector("#note-list");
    if (list) {
      list.addEventListener("click", async function (event) {
        var item = event.target.closest("[data-note-open]");
        if (!item) return;
        await flushSave();
        notesSelected = item.dataset.noteOpen;
        refresh();
      });
      list.addEventListener("contextmenu", function (event) {
        var item = event.target.closest("[data-note-open]");
        if (!item) return;
        var note = ((hub.notes && hub.notes.notes) || []).filter(function (row) { return row.id === item.dataset.noteOpen; })[0];
        if (note) openContextMenu(event, noteMenu(note, refresh));
      });
    }
    var editor = view.querySelector("#note-editor");
    if (editor) editor.addEventListener("click", async function (event) {
      var button = event.target.closest("[data-note-copy],[data-note-pin],[data-note-drop]");
      var note = ((hub.notes && hub.notes.notes) || []).filter(function (row) { return row.id === notesSelected; })[0];
      if (!button || !note) return;
      try {
        if (button.hasAttribute("data-note-copy")) { await copyText(noteMarkdown({ at: note.at, text: currentText().trim() || note.text })); return; }
        if (button.hasAttribute("data-note-pin")) {
          var pinned = pinId() === note.id;
          setPin(pinned ? "" : note.id);
          await flushSave();
          refresh();
          return;
        }
        clearTimeout(noteSaveTimer);
        noteSaveTimer = 0;
        noteSavePending = false;
        var reply = await api("/notes/delete", { method: "POST", body: JSON.stringify({ id: note.id }) });
        hub.notes = reply && Array.isArray(reply.notes) ? reply : { notes: [] };
        if (pinId() === note.id) setPin("");
        notesSelected = (hub.notes.notes[0] && hub.notes.notes[0].id) || "";
        refresh();
      } catch (error) { reportError(error); }
    });
  }
