  function icon(name, size) {
    return (
      '<svg aria-hidden="true" style="inline-size:' +
      (size || 16) +
      'px;block-size:' +
      (size || 16) +
      'px"><use href="#i-' +
      name +
      '"/></svg>'
    );
  }

  function svgIcon(name, size) {
    return '<svg viewBox="0 0 24 24" aria-hidden="true" style="inline-size:' + (size || 16) + 'px;block-size:' + (size || 16) + 'px"><use href="#i-' + name + '"/></svg>';
  }
