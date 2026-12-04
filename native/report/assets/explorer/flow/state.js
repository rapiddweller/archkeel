  // The one door of a user action: dispatch(action) and its transitions (AD-734).
  // A part of the Explorer: tools/browser_runtime.py joins the parts of flow/ into one script.
  // E3: up one level is derived from S.path; the level that you leave is selected in its parent.
  function atlasUp() {
    if (!S.path.length) return;
    navigate();
    const child = S.path.at(-1);
    S.path = S.path.slice(0, -1);
    setTargetDetails(false);
    S.selection = { type: "node", id: child.id }; S.module = null; S.cell = null; S.content = null;
    routeNotice = null; positions = Object.create(null); render(); fit();
  }

  // A new layout of the same state: the size of the page changed.
  function relayout() { positions = Object.create(null); render(); fit(true, { whole: true }); }

  function goToDepth(depth) {
    navigate();
    setTargetDetails(false);
    S.path = S.path.slice(0, depth); S.selection = null; routeNotice = null;
    S.module = null; S.cell = null; S.content = null; positions = Object.create(null); render(); fit();
  }

  function selectAtlasSheet(level, { cell, module, selection }) {
    S.cell = cell; S.module = module; S.selection = selection;
    setTargetDetails(true); syncRoute(); atlasSheet(level);
  }

  function setAtlasView(nextView) { S.view = nextView; }

  // AD-734: the one door of a user action. Each case is one transition of S and draws its result.
  function dispatch(action) {
    historyMode = "replace";
    try { transition(action); } finally { historyMode = "replace"; publishState(); }
  }

  function transition(action) {
    switch (action.type) {
      case "openLevel": openAtlasComponent(action.id ?? null, action.content ?? null); break;
      case "goToDepth": goToDepth(action.depth); break;
      case "open": openArchitectureEntity(action.id); break;
      case "openModule": openAtlasModule(action.id); break;
      case "up": atlasUp(); break;
      case "relayout": relayout(); break;
      case "collapse": restoreExpansion(); break;
      case "setView": switchArchitectureView(action.view); break;
      case "setContent": navigate(); S.content = action.content; render(); fit(); break;
      case "select": selectArchitectureSubject(action.kind || "node", action.id); break;
      case "clearSelection": S.selection = null; S.module = null; S.cell = null; render(); break;
      case "selectEdgeCell": selectAtlasSheet(atlasLevel(), { cell: action.cell, module: null, selection: null }); break;
      case "selectEdgeSource":
        selectAtlasSheet(atlasLevel(), { selection: { type: "node", id: action.id }, module: null, cell: null }); break;
      case "setDetails": setTargetDetails(action.open); render(); fit(); break;
      case "setTheme": setTheme(action.theme === "light" ? "light" : "dark"); break;
      case "openRule": {
        openAtlasComponent(action.rule.scope_id || null);
        setTargetDetails(true);
        const id = `atlas-assessment-${action.rule.id}`;
        if (["file:", "http:", "https:"].includes(location.protocol)) location.hash = encodeURIComponent(id);
        openAtlasFindingHash(id);
        break;
      }
      case "restoreRoute": S.pinnedTag = null; routeReady = false; readRoute(); render(); fit(); routeReady = true; syncRoute(true); break;
      case "present": {
        const has = (key) => Object.hasOwn(action, key);
        const perspective = has("perspective"), drawer = has("drawer");
        if (perspective) S.perspective = action.perspective;
        if (has("pinnedTag")) S.pinnedTag = action.pinnedTag;
        if (drawer) S.drawer = action.drawer;
        if (has("overlay")) S.overlay = action.overlay;
        if (has("pop")) S.pop = action.pop;
        // The perspective and the drawer are in the URL; an overlay, a popover and a pinned tag are not.
        if (perspective || drawer) syncRoute();
        break;
      }
      default: throw new Error(`Unknown Explorer action: ${action.type}`);
    }
  }
