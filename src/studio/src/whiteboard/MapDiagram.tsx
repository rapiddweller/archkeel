import { useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { Background, Controls, MiniMap, ReactFlow, useNodesState, type ReactFlowInstance } from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import type { StudioItem } from "../model/studio-model.js";
import { facets } from "../workspace/workspace-state.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { DiscoveryOverview, ModuleNavigator, UndrawnEvidence } from "./StructureInventory.js";
import {
  ConnectionToolbar, DiagramControls, fitViewOptions, InitialView, LinkPreviewPanel, loadSavedOrientation,
  PageCountBar, saveOrientation, VisibilityTracker, type CardVisibility, type FitRequest,
} from "./diagram-controls.js";
import { mapEdge, mapEdgeTypes } from "./edges.js";
import { layerOverview, layerPage } from "./layers.js";
import {
  buildLayoutGraph, connectionAnchors, filterCollapsedPage, focusMap, folderSection, isWithin,
  pageItems, searchScopeMatches, type LayoutOrientation,
} from "./layout.js";
import { isDenseRelationCount, type Placement } from "../uml/placement.js";
import { usePlacement } from "../uml/use-placement.js";
import { buildMapNodes, mapNodeTypes, NodeActions, type MapNode } from "./nodes.js";
import { bundleId, bundleRelations, emptyFacetInfo, selectRelations } from "./relations.js";

type PageProps = Omit<WhiteboardProps, "artifact"> & { observed: boolean; hasScan: boolean };
type Layout = Placement;

interface ExpandStateEvent {
  readonly snapshot: string;
  readonly parent: string;
  readonly expanded: readonly string[];
  readonly loading: readonly string[];
  readonly errors: Readonly<Record<string, string>>;
}

interface HistoryRestoreEvent {
  readonly snapshot: string;
  readonly parent: string;
  readonly viewport: { x: number; y: number; zoom: number } | null;
  readonly orientation: LayoutOrientation;
  readonly search: string;
  readonly collapsedGroups: readonly string[];
  readonly restoreToken: number;
}

function Diagram({
  layout, response, facet, levels, relations, internal, layers, collapsedSet, loadingIds, expandErrors,
  selectedId, onOpen, onSelect, onSelectEdge, onSelectBundle, onToggleExpand, observed, vertical,
  positions, onMove, edge, bundle, matchesBundle, neighborFocus = "all", onFitGroup, getViewport,
  viewportRestoreKey, historyRestoreKey, restoredViewport, onViewportChange, focusId, fitRequest,
  matchingIds, hasSearch, onVisibilityChange,
}: PageProps & {
  layout: Layout; relations: readonly EdgeBundle[];
  internal: ReadonlyMap<string, readonly EdgeBundle[]>;
  layers: ReturnType<typeof layerOverview>;
  collapsedSet: ReadonlySet<string>;
  loadingIds: ReadonlySet<string>;
  expandErrors: Readonly<Record<string, string>>;
  vertical: boolean; focusId: string | null;
  onToggleExpand: (item: StudioItem, expand: boolean) => void;
  onFitGroup: (fit: ((id: string) => void) | null) => void;
  historyRestoreKey: number;
  restoredViewport: { x: number; y: number; zoom: number } | null;
  fitRequest: FitRequest | null;
  matchingIds: ReadonlySet<string>;
  hasSearch: boolean;
  onVisibilityChange(v: CardVisibility): void;
}) {
  const key = `${response.snapshot}:${response.parent}`;
  const layoutKey = `explore:${response.parent}`;
  const items = useMemo(() => pageItems(response), [response]);
  const reading = neighborFocus !== "all";
  const initial = useMemo(() => buildMapNodes({
    layout, response, items, internal, layers, collapsedSet, loadingIds, expandErrors,
    positions, layoutKey, neighborFocus, observed, vertical, reading, matchingIds, hasSearch,
  }), [collapsedSet, expandErrors, hasSearch, internal, items, layout, layoutKey, layers, loadingIds, matchingIds, neighborFocus, observed, positions, reading, response, vertical]);
  const [nodes, setNodes, onNodesChange] = useNodesState<MapNode>(initial);
  useEffect(() => { setNodes(initial); }, [initial, setNodes]);
  const [hovered, setHovered] = useState<string | null>(null);
  const [showMiniMap, setShowMiniMap] = useState(false);
  const [previewId, setPreviewId] = useState<string | null>(null);
  const preview = previewId ? relations.find(line => bundleId(line) === previewId) : undefined;
  const selectedEdge = preview ? bundleId(preview) : bundle ? bundleId(bundle) : edge?.id ?? null;
  const [fitView, setFitView] = useState<ReactFlowInstance<MapNode>["fitView"]>();
  const actions = useMemo(() => ({ onOpen, onSelect, onSelectBundle, onToggleExpand }), [onOpen, onSelect, onSelectBundle, onToggleExpand]);
  const matching = useMemo(() => matchesBundle ? new Set(relations.filter(matchesBundle)) : null, [matchesBundle, relations]);
  const highlighted = useMemo(() => {
    const active = selectedId ?? hovered;
    if (!relations.length || (!active && !selectedEdge && !matching)) return null;
    const groups = new Set(response.groups.map(group => group.id));
    const visible = new Set(active ? [active] : []);
    for (const line of relations) {
      if ((active && (isWithin(items, groups, line.source.id, active) || isWithin(items, groups, line.target.id, active)))
        || bundleId(line) === selectedEdge || matching?.has(line)) {
        visible.add(line.source.id);
        visible.add(line.target.id);
      }
    }
    return visible;
  }, [hovered, items, relations, matching, response.groups, selectedEdge, selectedId]);
  const shownNodes = useMemo<MapNode[]>(() => nodes.map(node => ({
    ...node, selected: node.id === selectedId,
    className: reading && node.id === focusId ? "ak-focus-card"
      : highlighted && node.type !== "scopeGroup" && !highlighted.has(node.id) ? "ak-wb-context-card" : undefined,
  })), [focusId, highlighted, nodes, reading, selectedId]);
  const byId = useMemo(() => new Map(nodes.map(node => [node.id, node])), [nodes]);
  const pendingClick = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(pendingClick.current), [key, facet, selectedId]);
  const inspect = useCallback((line: EdgeBundle) => {
    clearTimeout(pendingClick.current);
    setPreviewId(bundleId(line));
  }, []);
  function closePreview() {
    setPreviewId(null);
    if (previewId) document.querySelector<SVGGElement>(`.react-flow__edge[data-id="${CSS.escape(previewId)}"]`)?.focus();
  }
  const violations = useContext(ViolationContext);
  const stubIds = useMemo(() => new Set(response.stubs.map(stub => stub.id)), [response.stubs]);
  const directionFor = useCallback((candidate: EdgeBundle): "in" | "out" | null => {
    if (focusId) {
      const groups = new Set(response.groups.map(group => group.id));
      const inbound = isWithin(items, groups, candidate.target.id, focusId);
      const outbound = isWithin(items, groups, candidate.source.id, focusId);
      if (outbound && (!inbound || neighborFocus === "out")) return "out";
      if (inbound) return "in";
      return null;
    }
    if (stubIds.has(candidate.source.id)) return "in";
    if (stubIds.has(candidate.target.id)) return "out";
    return null;
  }, [focusId, items, neighborFocus, response.groups, stubIds]);
  const edges = useMemo(() => {
    const moved = new Set<string>();
    for (const { id, position, parentId } of layout.nodes) {
      const current = byId.get(id)?.position;
      if (current?.x !== position.x || current?.y !== position.y || (parentId && moved.has(parentId))) moved.add(id);
    }
    const active = selectedId ?? hovered;
    return relations.map(line => {
      const { source, target } = line;
      const id = bundleId(line);
      const matchesContext = Boolean(matching?.has(line));
      const focused = id === selectedEdge || matchesContext || source.id === active || target.id === active;
      let route = layout.routes.get(id);
      if (moved.has(source.id) || moved.has(target.id)) route = undefined;
      const muted = !focused && (highlighted !== null || (!layers && isDenseRelationCount(relations.length)));
      return mapEdge(line, route, focused, muted, inspect, violations.has(`${source.id}\u0000${target.id}`), directionFor(line));
    });
  }, [byId, directionFor, highlighted, hovered, inspect, layers, layout, matching, selectedEdge, selectedId, violations, relations]);
  const selected = selectedId === null ? undefined : byId.get(selectedId);
  const focusSelected = () => {
    if (!selected || !fitView) return;
    const visible = selected.type === "scopeGroup" ? [selected.id] :
      [selected.id, ...relations.flatMap(({ source, target }) =>
        source.id === selected.id ? [target.id] : target.id === selected.id ? [source.id] : [])];
    const ids = new Set(visible);
    void fitView({ ...fitViewOptions, duration: 180, nodes: nodes.filter(({ id }) => ids.has(id)) });
  };
  const effectiveRestoreKey = (viewportRestoreKey ?? 0) + historyRestoreKey * 1000;
  const effectiveViewport = historyRestoreKey > 0 && restoredViewport ? restoredViewport : getViewport?.();
  return <NodeActions.Provider value={actions}>
    <ReactFlow nodes={shownNodes} edges={edges} onNodesChange={onNodesChange} nodeTypes={mapNodeTypes} edgeTypes={mapEdgeTypes}
      className={isDenseRelationCount(relations.length) ? "ak-dense-lines" : undefined}
      proOptions={{ hideAttribution: true }}
      onInit={(flow) => {
        setFitView(() => flow.fitView);
        onFitGroup((id: string) => {
          const node = flow.getNode(id);
          if (node) void flow.fitView({ ...fitViewOptions, duration: 180, nodes: [node] });
        });
      }}
      nodesConnectable={false} nodesFocusable={false} disableKeyboardA11y deleteKeyCode={null}
      zIndexMode="manual" minZoom={0.06} maxZoom={2.5} zoomOnDoubleClick={false}
      onNodeClick={(event, node) => {
        clearTimeout(pendingClick.current);
        setPreviewId(null);
        const { item } = node.data;
        if (event.shiftKey || event.metaKey || event.ctrlKey) onSelect(item);
        else if (item.kind !== "component") onOpen(item);
        else if (event.detail < 2) pendingClick.current = setTimeout(() => onSelect(item), 300);
      }}
      onNodeDoubleClick={(_, node) => { clearTimeout(pendingClick.current); onOpen(node.data.item); }}
      onNodeMouseEnter={(_, node) => setHovered(node.id)}
      onNodeMouseLeave={() => setHovered(null)}
      onNodeDragStop={(_, node) => { if (neighborFocus === "all") onMove(layoutKey, node.id, node.position); }}
      onMove={(_, nextViewport) => { if (neighborFocus === "all") onViewportChange?.(nextViewport); }}
      onPaneClick={() => { clearTimeout(pendingClick.current); setPreviewId(null); onSelect(null); }}
      onEdgeClick={(_, edge) => { if (edge.data) inspect(edge.data.bundle); }}>
      {preview && <LinkPreviewPanel preview={preview} response={response} onClose={closePreview}
        onSelectEdge={record => { setPreviewId(null); onSelectEdge(record); }}
        onSelectBundle={next => { setPreviewId(null); onSelectBundle(next); }} />}
      <InitialView focusId={neighborFocus === "all" ? null : focusId} key={`${key}:${facet}:${levels?.files ? "files" : "items"}`}
        viewport={neighborFocus === "all" ? effectiveViewport : null}
        viewportRestoreKey={effectiveRestoreKey} fitRequest={fitRequest}
        onViewportChange={neighborFocus === "all" ? onViewportChange : undefined} />
      <VisibilityTracker nodes={shownNodes} onChange={onVisibilityChange} />
      <Background gap={20} color="var(--wb-dot)" />
      <Controls showInteractive={false} fitViewOptions={fitViewOptions}>
        {selected && <button className="react-flow__controls-button" type="button" onClick={focusSelected}
          aria-label="Fit selection and connected items" title="Fit selection and connected items">◎</button>}
        {(nodes.length > 40 || isDenseRelationCount(relations.length)) &&
          <button className="react-flow__controls-button" type="button" aria-pressed={showMiniMap}
            onClick={() => setShowMiniMap(open => !open)}
            aria-label={showMiniMap ? "Hide minimap" : "Show minimap"}
            title={showMiniMap ? "Hide minimap" : "Show minimap"}>🗺</button>}
      </Controls>
      {showMiniMap && (nodes.length > 40 || isDenseRelationCount(relations.length)) &&
        <MiniMap pannable zoomable nodeColor="var(--wb-minimap-node)"
          maskColor="var(--wb-minimap-mask)" style={{ width: 150, height: 100 }} />}
    </ReactFlow>
  </NodeActions.Provider>;
}

export function MapDiagram(props: PageProps & { inventory: boolean }) {
  const { response: scope, facet } = props;
  const response = useMemo(() => {
    const owner = scope.scope_chain.find(item => item.id === scope.parent);
    if (!owner || facet !== "declared" || !scope.edges.some(edge => edge.drawn && edge.kind === "requires" &&
      (edge.source === owner.id || edge.target === owner.id))) return scope;
    return { ...scope, items: [owner, ...scope.items] };
  }, [scope, facet]);
  const [narrow, setNarrow] = useState(() => matchMedia("(max-width: 600px)").matches);
  useEffect(() => {
    const media = matchMedia("(max-width: 600px)");
    const update = () => setNarrow(media.matches);
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);

  const scopeKey = `${response.snapshot}:${response.parent}`;
  const [orientation, setOrientation] = useState<LayoutOrientation>(() => loadSavedOrientation(response.parent));
  const [search, setSearch] = useState("");
  const [localCollapsed, setLocalCollapsed] = useState<Set<string>>(() => new Set());
  const [expandedLayers, setExpandedLayers] = useState<Set<string>>(() => new Set());
  const [expandState, setExpandState] = useState<{ expanded: Set<string>; loading: Set<string>; errors: Record<string, string> }>(
    () => ({ expanded: new Set(), loading: new Set(), errors: {} }),
  );
  const [fitRequest, setFitRequest] = useState<FitRequest | null>(null);
  const [historyRestore, setHistoryRestore] = useState<{ token: number; viewport: { x: number; y: number; zoom: number } | null }>({ token: 0, viewport: null });
  const [visibility, setVisibility] = useState<CardVisibility>({ visible: 0, total: 0, clipped: 0 });
  const prevScopeRef = useRef(scopeKey);
  useEffect(() => {
    if (prevScopeRef.current !== scopeKey) {
      prevScopeRef.current = scopeKey;
      setOrientation(loadSavedOrientation(response.parent));
      setSearch("");
      setLocalCollapsed(new Set());
      setExpandedLayers(new Set());
      setExpandState({ expanded: new Set(), loading: new Set(), errors: {} });
    }
  }, [response.parent, scopeKey]);

  useEffect(() => {
    const onExpand = (event: Event) => {
      const detail = (event as CustomEvent<ExpandStateEvent>).detail;
      if (!detail || detail.snapshot !== response.snapshot || detail.parent !== response.parent) return;
      setExpandState(prev => {
        const sameExp = prev.expanded.size === detail.expanded.length && detail.expanded.every(id => prev.expanded.has(id));
        const sameLoad = prev.loading.size === detail.loading.length && detail.loading.every(id => prev.loading.has(id));
        const prevErr = Object.entries(prev.errors);
        const nextErr = Object.entries(detail.errors);
        const sameErr = prevErr.length === nextErr.length && nextErr.every(([k, v]) => prev.errors[k] === v);
        if (sameExp && sameLoad && sameErr) return prev;
        return { expanded: new Set(detail.expanded), loading: new Set(detail.loading), errors: detail.errors };
      });
    };
    const onRestore = (event: Event) => {
      const detail = (event as CustomEvent<HistoryRestoreEvent>).detail;
      if (!detail || detail.snapshot !== response.snapshot || detail.parent !== response.parent) return;
      setOrientation(detail.orientation);
      setSearch(detail.search);
      setLocalCollapsed(new Set(detail.collapsedGroups));
      if (detail.viewport) setHistoryRestore({ token: detail.restoreToken, viewport: detail.viewport });
    };
    window.addEventListener("ak:explore-expand-state", onExpand);
    window.addEventListener("ak:explore-history-restore", onRestore);
    window.dispatchEvent(new CustomEvent("ak:explore-sync-request"));
    return () => {
      window.removeEventListener("ak:explore-expand-state", onExpand);
      window.removeEventListener("ak:explore-history-restore", onRestore);
    };
  }, [response.parent, response.snapshot]);

  useEffect(() => {
    window.dispatchEvent(new CustomEvent("ak:explore-diagram-prefs", {
      detail: { snapshot: response.snapshot, parent: response.parent, orientation, search, collapsedGroups: [...localCollapsed] },
    }));
  }, [localCollapsed, orientation, response.parent, response.snapshot, search]);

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
  const { lines, internal, stubs } = useMemo(() => {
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
  const [chosenAnchor, setChosenAnchor] = useState<string | null>(null);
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
  // Stop arbitrary child auto-selection: only focus an explicitly chosen anchor in file/folder scopes.
  const explicitAnchor = activeFocusId ?? [props.selectedId, discovery?.focus ?? chosenAnchor]
    .find(id => anchors.some(({ item }) => item.id === id)) ?? null;
  const anchor = explicitAnchor ?? (!fileFocus && denseLinks
    ? anchors.find(({ item }) => !item.stub)?.item.id ?? anchors[0]?.item.id ?? null : null);
  const anchorItem = anchor ? entries.get(anchor) : undefined;
  const reading = dense && (fileFocus || !wholeMap) && !!anchor;
  function chooseAnchor(id: string | null) {
    if (discovery) discovery.focusFile(id);
    else setChosenAnchor(id);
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
  const levelKey = props.levels?.files ? "files" : "items";
  const stableKey = `${scopeKey}:${levelKey}:${facet}:${reading ? `c:${anchor}:${mode}:${offset}` : focusMode}`;
  const stableRef = useRef<{ key: string; layout: Layout; focused: typeof focused; vertical: boolean } | null>(null);
  if (layout && !empty) stableRef.current = { key: stableKey, layout, focused, vertical };
  const activeLayout = layout ?? (layout === undefined && !empty && stableRef.current?.key === stableKey ? stableRef.current.layout : layout);
  const activeFocused = layout ? focused : (stableRef.current?.key === stableKey ? stableRef.current.focused : focused);
  const activeVertical = layout ? vertical : (stableRef.current?.key === stableKey ? stableRef.current.vertical : vertical);
  const [fitGroup, setFitGroup] = useState<((id: string) => void) | null>(null);
  const { matched: matchingIds, direct: directMatchIds } = useMemo(
    () => searchScopeMatches(activeFocused.page, entries, search),
    [activeFocused.page, entries, search],
  );

  const onToggleExpand = useCallback((item: StudioItem, expand: boolean) => {
    if (layers?.has(item.id)) {
      setExpandedLayers(prev => { const next = new Set(prev); if (expand) next.add(item.id); else next.delete(item.id); return next; });
      return;
    }
    if (expandState.expanded.has(item.id) || !response.groups.some(group => group.id === item.id)) {
      window.dispatchEvent(new CustomEvent("ak:explore-expand-request", {
        detail: { snapshot: response.snapshot, parent: response.parent, action: expand ? "expand" : "collapse", item },
      }));
      return;
    }
    setLocalCollapsed(prev => { const next = new Set(prev); if (expand) next.delete(item.id); else next.add(item.id); return next; });
  }, [expandState.expanded, layers, response.groups, response.parent, response.snapshot]);

  const requestFit = useCallback((kind: FitRequest["kind"], ids?: readonly string[]) => {
    setFitRequest(prev => ({ seq: (prev?.seq ?? 0) + 1, kind, ids }));
  }, []);
  const canCollapseAll = expandState.expanded.size > 0 || expandedLayers.size > 0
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
  const truncatedScope = !response.scope_complete || response.scope_truncated === true || response.coverage?.complete === false || response.coverage?.truncated === true;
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
      : activeLayout ? <Diagram
        key={reading ? `connections:${anchor}:${mode}:${offset}:${chunkSize}` : focusMode === "all" ? "all" : `${focusMode}:${focusId ?? "boundary"}`}
        {...props} response={activeFocused.page} layout={activeLayout}
        onOpen={item => overview && item.kind === "module" && !item.stub ? chooseAnchor(item.id) : props.onOpen(item)}
        onToggleExpand={onToggleExpand}
        relations={activeFocused.lines} internal={activeFocused.internal} layers={layers}
        collapsedSet={collapsed} loadingIds={expandState.loading} expandErrors={expandState.errors}
        focusId={reading ? anchor : focusId} neighborFocus={mode} vertical={activeVertical}
        onFitGroup={(fit) => setFitGroup(() => fit)}
        historyRestoreKey={historyRestore.token} restoredViewport={historyRestore.viewport}
        fitRequest={fitRequest} matchingIds={matchingIds} hasSearch={search.trim().length > 0}
        onVisibilityChange={setVisibility} />
      : <p className="ak-wb-state" role="alert">The diagram layout failed.</p>}
  </div>;
  return <>
    {evidence}
    {!empty && <DiagramControls
      orientation={orientation}
      onOrientationChange={next => { setOrientation(next); saveOrientation(response.parent, next); requestFit("orientation"); }}
      hasSelection={Boolean(props.selectedId && [...activeFocused.page.items, ...activeFocused.page.groups, ...activeFocused.page.stubs].some(i => i.id === props.selectedId))}
      onFitScope={() => requestFit("scope")}
      onFitSelected={() => { if (props.selectedId) requestFit("selected", [props.selectedId]); }}
      canCollapseAll={canCollapseAll}
      canExpandAll={collapsed.size > 0}
      onCollapseAll={() => {
        setExpandedLayers(new Set());
        setLocalCollapsed(new Set(response.groups.filter(g => !expandState.expanded.has(g.id)).map(g => g.id)));
        if (expandState.expanded.size > 0) {
          window.dispatchEvent(new CustomEvent("ak:explore-expand-request", {
            detail: { snapshot: response.snapshot, parent: response.parent, action: "collapse-all" },
          }));
        }
      }}
      onExpandAll={() => { setLocalCollapsed(new Set()); if (layers) setExpandedLayers(new Set(layers.keys())); }}
      search={search} onSearchChange={setSearch} matchCount={directMatchIds.length}
      totalItems={activeFocused.page.items.length + activeFocused.page.stubs.length}
      onFitMatches={() => { if (directMatchIds.length) requestFit("matches", directMatchIds); }}
      visibility={visibility}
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
