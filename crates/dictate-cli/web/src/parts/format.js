  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (mark) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[mark];
    });
  }

  function el(id) {
    return document.getElementById(id);
  }

  function aiStage() {
    return { label: "Beta", on: true };
  }
