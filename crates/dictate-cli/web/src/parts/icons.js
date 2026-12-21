  function icon(name, size) {
    var px = (size || 16) + "px";
    return '<svg aria-hidden="true" style="inline-size:' + px + ";block-size:" + px + '"><use href="#i-' + name + '"/></svg>';
  }

