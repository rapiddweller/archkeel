import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import type { StudioItem } from "../model/studio-model.js";
import { facets } from "../workspace/workspace-state.js";
import { DiscoveryOverview, ModuleNavigator, UndrawnEvidence } from "./StructureInventory.js";
import {
  ConnectionToolbar, DiagramControls, PageCountBar, type CardVisibility, type FitRequest,
} from "./diagram-controls.js";
import { DiagramCanvas, type DiagramPageProps } from "./DiagramCanvas.js";
import { layerOverview, layerPage } from "./layers.js";
import {
  buildLayoutGraph, connectionAnchors, filterCollapsedPage, focusMap, folderSection,
  pageItems, planSearchReveal, searchScopeMatches, type LayoutOrientation,
} from "./layout.js";
import { isDenseRelationCount, type Placement } from "../uml/placement.js";
import { usePlacement } from "../uml/use-placement.js";
import { bundleRelations, drawableEndpointIds, emptyFacetInfo, selectRelations } from "./relations.js";

type DiagramViewPrefs = NonNullable<WhiteboardProps["exploreView"]>["prefs"];

const DEFAULT_PREFS: DiagramViewPrefs = {
  orientation: "auto",
  search: "",
  collapsedGroups: [],
  expandedLayers: [],
};
const EMPTY_ERRORS: Readonly<Record<string, string>> = {};
const ZERO_VISIBILITY: CardVisibility = { visible: 0, total: 0, clipped: 0 };

function toggleListMember(list: readonly string[], id: string, include: boolean): string[] {
  if (include) return list.includes(id) ? [...list] : [...list, id];
  return list.filter(entry => entry !== id);
}

export function MapDiagram(props: DiagramPageProps & { inventory: boolean }) {
  const { response: scope, facet, exploreView, scopeExpansion, onResetPositions } = props;
  const response = useMemo(() => {
    const owner = scope.scope_chain.find(item => item.id === scope.parent);
    if (!owner || [...scope.items, ...scope.groups, ...scope.stubs].some(item => item.id === owner.id)) return scope;
    return drawableEndpointIds(scope, scope.edges, facet).has(owner.id)
      ? { ...scope, items: [owner, ...scope.items] } : scope;
  }, [scope, facet]);
  const [narrow, setNarrow] = useState(() => matchMedia("(max-width: 600px)").matches);
  useEffect(() => {
    const media = matchMedia("(max-width: 600px)");
    const update = () => setNarrow(media.matches);
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);

  const scopeKey = `${response.snapshot}:${response.parent}`;
  const levelKey = props.levels?.files ? "files" : "items";
  const viewKey = `${scopeKey}:${levelKey}:${facet}`;
  const [localPrefsState, setLocalPrefsState] = useState<{ scopeKey: string; prefs: DiagramViewPrefs }>(
    () => ({ scopeKey, prefs: DEFAULT_PREFS }),
  );
  const prefs = exploreView
    ? exploreView.prefs
    : localPrefsState.scopeKey === scopeKey ? localPrefsState.prefs : DEFAULT_PREFS;
  const updatePrefs = useCallback((updater: DiagramViewPrefs | ((prev: DiagramViewPrefs) => DiagramViewPrefs)) => {
    if (exploreView) {
      exploreView.updatePrefs(updater);
      return;
    }
    setLocalPrefsState(prev => {
      const base = prev.scopeKey === scopeKey ? prev.prefs : DEFAULT_PREFS;
      const next = typeof updater === "function" ? updater(base) : updater;
      return { scopeKey, prefs: next };
    });
  }, [exploreView, scopeKey]);

  const { orientation, search } = prefs;
  const localCollapsed = useMemo(() => new Set(prefs.collapsedGroups), [prefs.collapsedGroups]);
  const expandedLayers = useMemo(() => new Set(prefs.expandedLayers), [prefs.expandedLayers]);
  const expandedSet = useMemo(() => new Set(scopeExpansion?.expanded ?? []), [scopeExpansion?.expanded]);
  const loadingSet = useMemo(() => new Set(scopeExpansion?.loading ?? []), [scopeExpansion?.loading]);
  const expandErrors = scopeExpansion?.errors ?? EMPTY_ERRORS;
  const [fitRequestState, setFitRequestState] = useState<{ viewKey: string; value: FitRequest | null }>(
    () => ({ viewKey, value: null }),
  );
  const fitRequest = fitRequestState.viewKey === viewKey ? fitRequestState.value : null;
  const fitSeqRef = useRef(0);
  const [visibilityState, setVisibilityState] = useState<{ viewKey: string; value: CardVisibility }>(
    () => ({ viewKey, value: ZERO_VISIBILITY }),
  );
  const activeVisibility = visibilityState.viewKey === viewKey ? visibilityState.value : ZERO_VISIBILITY;
  const handleVisibilityChange = useCallback((value: CardVisibility) => {
    setVisibilityState({ viewKey, value });
  }, [viewKey]);

  const entries = useMemo(() => pageItems(response), [response]);
  const { drawn, notDrawn, undrawnReasons } = useMemo(() =>
    selectRelations(response.edges, facet, new Set(entries.keys())), [entries, facet, response.edges]);
  const layers = useMemo(() => layerOverview(response), [response]);
  const collapsed = useMemo(() => {
    const next = new Set<string>(localCollapsed);
    if (layers) {
      for (const id of layers.keys()) {
        if (!expandedLayers.has(id)) next.add(id);
      }
    }
    return next;
  }, [expandedLayers, layers, localCollapsed]);
  const { lines, internal, stubs, stubEndpoints } = useMemo(() => {
    const bundles = bundleRelations(entries, response, drawn, collapsed);
    if (props.inventory && bundles.stubs.length) {
      const outside = new Set(bundles.stubs.map(item => item.id));
      const boundary = (line: EdgeBundle) => Number(outside.has(line.source.id) || outside.has(line.target.id));
      bundles.lines.sort((a, b) => boundary(a) - boundary(b));
    }
    return bundles;
  }, [collapsed, drawn, entries, props.inventory, response]);
  const page = useMemo(() => {
    const base = layers ? layerPage(response, new Map([...layers].filter(([id]) => collapsed.has(id)))) : response;
    return { ...filterCollapsedPage(base, collapsed, entries), stubs };
  }, [collapsed, entries, layers, response, stubs]);
  const focusMode = facet === "structure" ? "all" : props.neighborFocus ?? "all";
  const focusId = props.neighborAnchor?.id ?? null;
  const activeFocusId = focusMode === "all" ? null : focusId;
  const discovery = props.levels?.kind === "discovery" ? props.levels : null;
  const overview = !!discovery && !discovery.files;
  const fileFocus = discovery ? discovery.files :
    props.inventory && (page.items.length + stubs.length > (narrow ? 3 : lines.length ? 6 : 4) || lines.length > 8);
  const [chosenAnchorState, setChosenAnchorState] = useState<{ scopeKey: string; id: string | null }>(
    () => ({ scopeKey, id: null }),
  );
  const chosenAnchor = chosenAnchorState.scopeKey === scopeKey ? chosenAnchorState.id : null;
  const stage = useRef<HTMLDivElement>(null);
  const [capacity, setCapacity] = useState(4);
  useEffect(() => {
    if (overview || !props.inventory || !stage.current) return;
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      setCapacity(Math.max(1, Math.min(width < 760 ? 2 : 5, Math.floor((height - 72) / 96))));
    });
    observer.observe(stage.current);
    return () => observer.disconnect();
  }, [props.inventory, overview]);
  const denseLinks = !overview && isDenseRelationCount(lines.length) && !layers && internal.size === 0;
  const dense = fileFocus || denseLinks;
  const [wholeMap, setWholeMap] = useState(false);
  const anchors = useMemo(() => {
    if (!dense) return [];
    const candidates = connectionAnchors(lines, page.items);
    if (!fileFocus) return candidates;
    const local = new Set(page.items.map(item => item.id));
    return candidates.filter(({ item }) => local.has(item.id));
  }, [dense, fileFocus, lines, page.items]);
  const ownerKind = response.scope_chain.find(item => item.id === response.parent)?.kind;
  const directoryScope = ownerKind === "directory";
  // Selecting a card for Inspector or Fit Selected must never collapse a file/folder diagram into single-file focus.
  // Directory scopes open on their full file canvas; component/range inventories default to their focused anchor.
  const explicitFocus = activeFocusId ?? (discovery ? discovery.focus : chosenAnchor);
  const explicitAnchor = [explicitFocus, ...(!fileFocus ? [props.selectedId] : [])]
    .find(id => id != null && anchors.some(({ item }) => item.id === id)) ?? null;
  const defaultFileAnchor = fileFocus && !directoryScope && !wholeMap;
  const anchor = explicitAnchor ?? ((defaultFileAnchor || (!fileFocus && denseLinks))
    ? anchors.find(({ item }) => !item.stub)?.item.id ?? anchors[0]?.item.id ?? null : null);
  const anchorItem = anchor ? entries.get(anchor) : undefined;
  const reading = dense && (fileFocus || !wholeMap) && !!anchor;
  function chooseAnchor(id: string | null) {
    if (discovery) discovery.focusFile(id);
    else {
      setChosenAnchorState({ scopeKey, id });
      if (fileFocus && !directoryScope) setWholeMap(id === null);
    }
    setChunk({ anchor: id ?? "", offset: 0 });
    props.onSelect(null);
  }
  const mode = reading && focusMode === "all" ? "both" : focusMode;
  const anchored = useMemo(() => focusMap(page, lines, internal, mode, reading ? anchor : activeFocusId),
    [activeFocusId, anchor, internal, lines, mode, page, reading]);
  const [chunk, setChunk] = useState({ anchor: "", offset: 0 });
  const chunkSize = fileFocus ? capacity : narrow ? 3 : 6;
  const offset = chunk.anchor === anchor && chunk.offset < anchored.lines.length ? Math.floor(chunk.offset / chunkSize) * chunkSize : 0;
  const focused = useMemo(() => {
    if (!reading) return anchored;
    if (fileFocus && !lines.length && anchor) {
      return { ...anchored, page: folderSection(page, anchor, Math.min(4, chunkSize)) };
    }
    return focusMap(page, anchored.lines.slice(offset, offset + chunkSize), internal, mode, anchor);
  }, [anchor, anchored, chunkSize, fileFocus, internal, lines, mode, offset, page, reading]);
  const { graph: input, vertical } = useMemo(() => buildLayoutGraph(focused.page, focused.lines, collapsed, narrow, overview, orientation),
    [collapsed, focused, narrow, orientation, overview]);
  const empty = !input.children?.length;
  const evidenceOnly = facet !== "structure" && !drawn.length;
  const layout = usePlacement(empty ? null : input);
  // Keep last resolved layout for the same scope+level+facet so incremental expand/collapse/orientation updates never flicker.
  const stableKey = `${viewKey}:${reading ? `c:${anchor}:${mode}:${offset}` : focusMode}`;
  const [stable, setStable] = useState<{
    key: string;
    orientation: LayoutOrientation;
    layout: Placement;
    focused: typeof focused;
    vertical: boolean;
  } | null>(null);
  useEffect(() => {
    if (layout && !empty) {
      setStable({ key: stableKey, orientation, layout, focused, vertical });
    }
  }, [empty, focused, layout, orientation, stableKey, vertical]);
  const useStable = layout === undefined && !empty && stable?.key === stableKey;
  const activeLayout = useStable ? stable.layout : layout;
  const activeFocused = useStable ? stable.focused : focused;
  const activeVertical = useStable ? stable.vertical : vertical;
  const activeLayoutOrientation = useStable ? stable.orientation : orientation;
  const [fitGroup, setFitGroup] = useState<((id: string) => void) | null>(null);
  // Search the full loaded scope (including collapsed groups and items outside the focus slice).
  const searchUniverse = useMemo(() => {
    if (!stubs.length) return response;
    const stubIds = new Set(response.stubs.map(item => item.id));
    const extra = stubs.filter(item => !stubIds.has(item.id));
    return extra.length ? { ...response, stubs: [...response.stubs, ...extra] } : response;
  }, [response, stubs]);
  const searchEntries = useMemo(() => pageItems(searchUniverse), [searchUniverse]);
  const { matched: matchingIds, direct: directMatchIds, total: searchableTotal } = useMemo(
    () => searchScopeMatches(searchUniverse, searchEntries, search, stubEndpoints),
    [searchEntries, searchUniverse, search, stubEndpoints],
  );
  const searchReveal = useMemo(
    () => planSearchReveal(
      searchUniverse, activeFocused.page, searchEntries, directMatchIds,
      collapsed, reading || focusMode !== "all", stubEndpoints,
    ),
    [activeFocused.page, collapsed, directMatchIds, focusMode, reading, searchEntries, searchUniverse, stubEndpoints],
  );

  const onToggleExpand = useCallback((item: StudioItem, expand: boolean) => {
    if (layers?.has(item.id)) {
      updatePrefs(prev => ({ ...prev, expandedLayers: toggleListMember(prev.expandedLayers, item.id, expand) }));
      return;
    }
    if (expandedSet.has(item.id) || !response.groups.some(group => group.id === item.id)) {
      if (expand) scopeExpansion?.expand(item);
      else scopeExpansion?.collapse(item.id);
      return;
    }
    updatePrefs(prev => ({ ...prev, collapsedGroups: toggleListMember(prev.collapsedGroups, item.id, !expand) }));
  }, [expandedSet, layers, response.groups, scopeExpansion, updatePrefs]);

  const requestFit = useCallback((kind: FitRequest["kind"], ids?: readonly string[], targetOrientation?: LayoutOrientation) => {
    fitSeqRef.current += 1;
    setFitRequestState({ viewKey, value: { seq: fitSeqRef.current, kind, ids, targetOrientation } });
  }, [viewKey]);
  const handleFitApplied = useCallback((seq: number) => {
    setFitRequestState(prev => (prev.value?.seq === seq ? { viewKey: prev.viewKey, value: null } : prev));
  }, []);
  function handleFitMatches() {
    if (!directMatchIds.length) return;
    if (searchReveal.expandGroups.length > 0) {
      const toExpand = new Set(searchReveal.expandGroups);
      updatePrefs(prev => ({
        ...prev,
        collapsedGroups: prev.collapsedGroups.filter(id => !toExpand.has(id)),
        expandedLayers: layers
          ? [...new Set([...prev.expandedLayers, ...searchReveal.expandGroups.filter(id => layers.has(id))])]
          : prev.expandedLayers,
      }));
    }
    if (searchReveal.exitFocus) {
      if (discovery && reading) {
        const matchAnchor = searchReveal.fitIds.find(id => anchors.some(({ item }) => item.id === id));
        if (matchAnchor) chooseAnchor(matchAnchor);
      } else {
        if (reading) {
          if (fileFocus) chooseAnchor(null);
          else setWholeMap(true);
        }
        if (focusMode !== "all") props.onNeighborFocusChange?.("all");
      }
    }
    requestFit("matches", searchReveal.fitIds);
  }
  const canCollapseAll = expandedSet.size > 0 || expandedLayers.size > 0
    || response.groups.some(group => !collapsed.has(group.id));
  const grouped = layers !== null || lines.length !== drawn.length;
  const showFitGroup = !fileFocus && page.groups.length > 1 && (facet === "structure" || layers || isDenseRelationCount(lines.length));
  const activeFacet = facets.find(entry => entry.id === facet);
  const facetLabel = activeFacet?.label ?? facet;
  const underlyingSites = drawn.reduce((total, edge) => total + (edge.count ?? 1), 0);
  const untargetedSites = response.edges.reduce((total, edge) => (
    edge.target === null && activeFacet?.kinds.includes(edge.kind) ? total + (edge.count ?? 1) : total
  ), 0);
  const emptyInfo = drawn.length === 0 ? emptyFacetInfo(facet, response, props.hasScan, untargetedSites, notDrawn.publisher) : null;
  const zeroHint = drawn.length > 0 ? null : emptyInfo ? `${emptyInfo.reason} (${emptyInfo.detail})` : "no local edges";
  const truncatedScope = !response.scope_complete || response.scope_truncated === true || response.coverage?.complete !== true || response.coverage?.truncated === true;
  const target = emptyInfo?.actionTarget;
  const action = target && emptyInfo.actionLabel && <button type="button" className="ak-wb-facet-link"
    onClick={() => props.onOpen(target)}>{emptyInfo.actionLabel}</button>;
  const evidence = (evidenceOnly || (overview && notDrawn.publisher > 0)) && activeFacet &&
    <UndrawnEvidence key={facet} empty={empty} label={facetLabel} entries={entries}
      records={response.edges.filter(edge => activeFacet.kinds.includes(edge.kind) && (evidenceOnly || !edge.drawn))}
      onSelectEdge={props.onSelectEdge}>{zeroHint}{action}</UndrawnEvidence>;
  const stageView = <div ref={stage} className="ak-wb-stage" data-connection-focus={reading || undefined} data-orientation={orientation}>
    {empty ? <p className="ak-wb-state">{truncatedScope ? "No items published for this incomplete scope." : "No items in this scope."}</p>
      : activeLayout === undefined ? <p className="ak-wb-state" role="status">Arranging the diagram…</p>
      : activeLayout ? <DiagramCanvas
        key={reading ? `connections:${anchor}:${mode}:${offset}:${chunkSize}` : focusMode === "all" ? "all" : `${focusMode}:${focusId ?? "boundary"}`}
        {...props} response={activeFocused.page} layout={activeLayout}
        layoutOrientation={activeLayoutOrientation} layoutFresh={Boolean(layout)}
        onOpen={item => overview && item.kind === "module" && !item.stub ? chooseAnchor(item.id) : props.onOpen(item)}
        onToggleExpand={onToggleExpand}
        relations={activeFocused.lines} internal={activeFocused.internal} layers={layers}
        collapsedSet={collapsed} loadingIds={loadingSet} expandErrors={expandErrors}
        focusId={reading ? anchor : focusId} neighborFocus={mode} vertical={activeVertical}
        onFitGroup={(fit) => setFitGroup(() => fit)}
        historyRestoreKey={exploreView?.viewportRestoreKey ?? 0}
        restoredViewport={exploreView?.restoredViewport ?? null}
        fitRequest={fitRequest} onFitApplied={handleFitApplied}
        matchingIds={matchingIds} hasSearch={search.trim().length > 0}
        onVisibilityChange={handleVisibilityChange} />
      : <p className="ak-wb-state" role="alert">The diagram layout failed.</p>}
  </div>;
  return <>
    {evidence}
    {!empty && <DiagramControls
      orientation={orientation}
      onOrientationChange={next => {
        onResetPositions?.(`explore:${response.parent}`);
        updatePrefs(prev => ({ ...prev, orientation: next }));
        requestFit("orientation", undefined, next);
      }}
      hasSelection={Boolean(props.selectedId && [...activeFocused.page.items, ...activeFocused.page.groups, ...activeFocused.page.stubs].some(i => i.id === props.selectedId))}
      onFitScope={() => requestFit("scope")}
      onFitSelected={() => { if (props.selectedId) requestFit("selected", [props.selectedId]); }}
      canCollapseAll={canCollapseAll}
      canExpandAll={collapsed.size > 0}
      onCollapseAll={() => {
        const nextCollapsed = response.groups.filter(g => !expandedSet.has(g.id)).map(g => g.id);
        updatePrefs(prev => ({ ...prev, expandedLayers: [], collapsedGroups: nextCollapsed }));
        if (expandedSet.size > 0) scopeExpansion?.collapseAll();
      }}
      onExpandAll={() => {
        updatePrefs(prev => ({ ...prev, collapsedGroups: [], expandedLayers: layers ? [...layers.keys()] : [] }));
      }}
      search={search}
      onSearchChange={next => updatePrefs(prev => ({ ...prev, search: next }))}
      matchCount={directMatchIds.length}
      hiddenMatchCount={searchReveal.hiddenMatches}
      totalItems={searchableTotal}
      onFitMatches={handleFitMatches}
      visibility={activeVisibility}
    />}
    {(dense && (reading || !fileFocus || discovery)) && <ConnectionToolbar
      discovery={Boolean(discovery)} reading={reading} fileFocus={fileFocus} facet={facet}
      anchor={anchor} anchorItem={anchorItem} anchors={anchors}
      anchoredCount={anchored.lines.length} focusedCount={focused.lines.length}
      offset={offset} chunkSize={chunkSize} wholeMap={wholeMap} focusMode={focusMode} totalLines={lines.length}
      onChooseAnchor={chooseAnchor} onChunkChange={setChunk} onToggleWholeMap={() => setWholeMap(v => !v)}
    />}
    {!evidenceOnly && (facet !== "structure" || showFitGroup) && <PageCountBar
      facet={facet} facetLabel={facetLabel} response={response} pageGroups={page.groups}
      selectedId={props.selectedId} focusMode={focusMode} reading={reading}
      focusedLines={focused.lines.length} anchoredLines={anchored.lines.length} totalLines={lines.length}
      drawnCount={drawn.length} underlyingSites={underlyingSites} grouped={grouped}
      hasLayout={Boolean(activeLayout)} empty={empty} zeroHint={zeroHint} truncatedScope={truncatedScope}
      omittedByFilter={lines.length - anchored.lines.length}
      internalCount={[...internal.values()].reduce((total, bundles) => total + bundles.length, 0)}
      shownInternal={[...focused.internal.values()].reduce((total, bundles) => total + bundles.length, 0)}
      notDrawn={notDrawn} untargetedSites={untargetedSites} undrawnReasons={undrawnReasons}
      overview={overview} showFitGroup={Boolean(showFitGroup)} action={action}
      onSelectGroup={group => { props.onSelect(group); fitGroup?.(group.id); }}
    />}
    {overview && discovery ? <DiscoveryOverview response={scope} levels={discovery} onFocus={chooseAnchor}>
      {stageView}
    </DiscoveryOverview> : <div className="ak-map-content">
      {fileFocus && <ModuleNavigator items={page.items} anchor={anchor ?? ""} onFocus={chooseAnchor} />}
      {stageView}
    </div>}
  </>;
}
