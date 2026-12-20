  var contextMenuNode = null;

  function closeContextMenu() {
    if (contextMenuNode) contextMenuNode.remove();
    contextMenuNode = null;
  }

  function contextMenuItems() {
    return contextMenuNode ? Array.prototype.slice.call(contextMenuNode.querySelectorAll(".ctx-item:not(:disabled)")) : [];
  }

  function openContextMenu(event, items) {
    event.preventDefault();
    closeContextMenu();
    var menu = document.createElement("div");
    menu.className = "ctx-menu";
    menu.setAttribute("role", "menu");
    items.forEach(function (item, index) {
      if (!item) {
        var sep = document.createElement("div");
        sep.className = "ctx-sep";
        menu.appendChild(sep);
        return;
      }
      var button = document.createElement("button");
      button.type = "button";
      button.className = "ctx-item" + (item.danger ? " is-danger" : "");
      button.setAttribute("role", "menuitem");
      button.dataset.ctxIndex = String(index);
      var label = document.createElement("span");
      label.textContent = item.label;
      button.appendChild(label);
      if (item.hint) {
        var hint = document.createElement("em");
        hint.textContent = item.hint;
        button.appendChild(hint);
      }
      button.disabled = Boolean(item.disabled);
      button.addEventListener("click", function () {
        closeContextMenu();
        if (item.run) item.run();
      });
      menu.appendChild(button);
    });
    document.body.appendChild(menu);
    var x = event.clientX;
    var y = event.clientY;
    if ((!x && !y) && event.target && event.target.closest) {
      var rect = event.target.closest("button,[data-ctx]").getBoundingClientRect();
      x = rect.left + 12;
      y = rect.bottom - 4;
    }
    var box = menu.getBoundingClientRect();
    menu.style.left = Math.max(6, Math.min(x, window.innerWidth - box.width - 6)) + "px";
    menu.style.top = Math.max(6, Math.min(y, window.innerHeight - box.height - 6)) + "px";
    contextMenuNode = menu;
    var first = contextMenuItems()[0];
    if (first) first.focus();
  }

  function moveContextMenu(step) {
    var stops = contextMenuItems();
    if (!stops.length) return;
    var at = stops.indexOf(document.activeElement);
    stops[(at + step + stops.length) % stops.length].focus();
  }

  document.addEventListener("keydown", function (event) {
    if (!contextMenuNode) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeContextMenu();
      return;
    }
    if (event.key === "ArrowDown") { event.preventDefault(); moveContextMenu(1); return; }
    if (event.key === "ArrowUp") { event.preventDefault(); moveContextMenu(-1); return; }
    if (event.key === "Tab") { event.preventDefault(); moveContextMenu(event.shiftKey ? -1 : 1); return; }
    if (event.key === "Enter") {
      var current = document.activeElement;
      if (current && current.classList && current.classList.contains("ctx-item")) {
        event.preventDefault();
        current.click();
      }
    }
  }, true);

  document.addEventListener("pointerdown", function (event) {
    if (contextMenuNode && !event.target.closest(".ctx-menu")) closeContextMenu();
  }, true);
  window.addEventListener("blur", closeContextMenu);
  window.addEventListener("resize", closeContextMenu);
