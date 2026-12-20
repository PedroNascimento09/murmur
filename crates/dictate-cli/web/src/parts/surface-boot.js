  var SURFACES = { island: bootIsland, companion: bootCompanion };
  var surfaceName = location.pathname.replace(/^\/+|\/+$/g, "");

  if (SURFACES[surfaceName]) {
    document.documentElement.dataset.surface = surfaceName;
    SURFACES[surfaceName]();
  }
