import { useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import {
  Background, Controls, getNodesBounds, getViewportForBounds, MiniMap, Panel, ReactFlow, useNodesInitialized,
  useNodesState, useReactFlow, useStore, type ReactFlowInstance,
} from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import { facets, system } from "../workspace/workspace-state.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { DiscoveryOverview, ModuleNavigator } from "./StructureInventory.js";
import { fileLabel, itemName, moduleLabels } from "./card-details.js";
import { mapEdge, mapEdgeTypes } from "./edges.js";
import { layerOverview, layerPage } from "./layers.js";
import { buildLayoutGraph, connectionAnchors, denseRelationLimit, focusMap, folderSection, isWithin, pageItems } from "./layout.js";
import type { Placement } from "../uml/placement.js";
import { usePlacement } from "../uml/use-placement.js";
import { mapNodeTypes, NodeActions, type MapNode } from "./nodes.js";
import { bundleId, bundleMatchesContext, bundleRelations, emptyFacetInfo, selectRelations } from "./relations.js";

type PageProps = Omit<WhiteboardProps, "artifact"> & { observed: boolean; hasScan: boolean };
type Layout = Placement;
// A fit never shrinks a card name below about 10 px (13 px at zoom 0.8): a large system is panned, not squeezed.
// The person can still zoom out to 0.06.
const READABLE_ZOOM = 0.8;
const fitViewOptions = { padding: 0.13, minZoom: READABLE_ZOOM, maxZoom: 1.15 };
const VIEW_MARGIN = 24;

// The first view of a page. A scope that fits at the readable zoom is centred at the largest zoom that shows it.
// A larger scope keeps the readable zoom and starts at its top-left corner, the root of the layout, so that nothing
// is cut off from the start: the rest is reached by pan, zoom or the minimap.
function InitialView({
  viewport,
  viewportRestoreKey = 0,
  focusId, onViewportChange,
}: {
  viewport?: { x: number; y: number; zoom: number } | null;
  viewportRestoreKey?: number;
  focusId?: string | null;
  onViewportChange?: (viewport: { x: number; y: number; zoom: number }) => void;
}) {
  const initialized = useNodesInitialized();
  const { getNodes, getNodesBounds: boundsOf, setViewport, getViewport } = useReactFlow();
  const width = useStore(state => state.width);
  const height = useStore(state => state.height);
  const fittedSize = useRef<{ width: number; height: number } | null>(null);
  useEffect(() => {
    if (!initialized || !viewport || viewportRestoreKey === 0) return;
    void setViewport(viewport);
  }, [initialized, setViewport, viewport, viewportRestoreKey]);
  useEffect(() => {
    if (!initialized || width === 0 || height === 0) return;
    // A focused diagram adapts to a moving divider. Preserve a saved free-pan view.
    const previous = fittedSize.current;
    if (previous && (!focusId || (previous.width === width && previous.height === height))) return;
    const top = getNodes().filter(node => !node.parentId);
    if (!top.length) return;
    fittedSize.current = { width, height };
    if (viewport) {
      void setViewport(viewport);
      return;
    }
    const bounds = getNodesBounds(top);
    // Give up the outer margin before clipping a readable diagram.
    const scale = Math.min(width / bounds.width, height / bounds.height);
    const padding = scale < 1 ? "6px" : fitViewOptions.padding;
    const fitted = getViewportForBounds(bounds, width, height, 0.06, fitViewOptions.maxZoom, padding);
    if (fitted.zoom >= READABLE_ZOOM) {
      void setViewport(fitted).then(() => onViewportChange?.(getViewport()));
      return;
    }
    if (focusId && getNodes().some(node => node.id === focusId)) {
      const anchor = boundsOf([focusId]);
      void setViewport({ x: width / 2 - (anchor.x + anchor.width / 2) * READABLE_ZOOM,
        y: height / 2 - (anchor.y + anchor.height / 2) * READABLE_ZOOM, zoom: READABLE_ZOOM });
      return;
    }
    const scaledWidth = bounds.width * READABLE_ZOOM;
    const x = scaledWidth <= width - 2 * VIEW_MARGIN
      ? (width - scaledWidth) / 2 - bounds.x * READABLE_ZOOM
      : VIEW_MARGIN - bounds.x * READABLE_ZOOM;
    void setViewport({ x, y: VIEW_MARGIN - bounds.y * READABLE_ZOOM, zoom: READABLE_ZOOM })
      .then(() => onViewportChange?.(getViewport()));
  }, [boundsOf, focusId, getNodes, getViewport, height, initialized, onViewportChange, setViewport, viewport, width]);
  return null;
}

function Diagram({
  layout, response, facet, relations, internal, layers, selectedId, onOpen, onSelect, onSelectEdge, onSelectBundle, observed, vertical,
  positions, onMove, edge, bundle, relationshipContext, neighborFocus = "all", onFitGroup, getViewport, viewportRestoreKey, onViewportChange, focusId,
}: PageProps & {
  layout: Layout; relations: readonly EdgeBundle[];
  internal: ReadonlyMap<string, readonly EdgeBundle[]>;
  layers: ReturnType<typeof layerOverview>;
  vertical: boolean; focusId: string | null;
  onFitGroup: (fit: ((id: string) => void) | null) => void;
}) {
  const key = `${response.snapshot}:${response.parent}`;
  const layoutKey = `explore:${response.parent}`;
  const items = useMemo(() => pageItems(response), [response]);
  const reading = neighborFocus !== "all";
  const initial = useMemo(() => {
    const groups = new Set(response.groups.map((group) => group.id));
    const outside = new Set(response.stubs.map(item => item.id));
    const labels = moduleLabels([...items.values()].filter(item => !item.path), reading);
    const placed = new Map(layout.nodes.map((node) => [node.id, node]));
    const childCounts = new Map<string, number>();
    for (const { id, parentId } of layout.nodes) {
      if (parentId && !groups.has(id)) childCounts.set(parentId, (childCounts.get(parentId) ?? 0) + 1);
    }
    return layout.nodes.flatMap(({ id, parentId, position, width, height }): MapNode[] => {
      const item = items.get(id);
      if (!item) return [];
      const group = groups.has(id);
      const layer = layers?.get(id);
      const saved = neighborFocus === "all" ? positions.get(layoutKey)?.get(id) : undefined;
      const holder = parentId === undefined ? undefined : placed.get(parentId);
      const bounded = saved && holder ? {
        x: Math.max(0, Math.min(holder.width - width, saved.x)),
        y: Math.max(0, Math.min(holder.height - height, saved.y)),
      } : saved;
      const node = {
        id, parentId, position: bounded ?? position, style: { width, height },
        width, height, zIndex: group ? 0 : 5,
      };
      return group
        ? [{ ...node, type: "scopeGroup", dragHandle: ".ak-wb-group-head", data: {
          item, observed, vertical, count: layer?.count ?? childCounts.get(id) ?? 0, countLabel: item.kind === "layer" ? "Components" : "Items",
          layer,
          internal: internal.get(id),
        } }]
        : [{ ...node, type: "card", extent: parentId ? "parent" : undefined, data: {
          item, observed, vertical, outside: outside.has(id), internal: internal.get(id), label: item.kind === "module" && item.path ? fileLabel(item) : labels.get(id),
        } }];
    });
  }, [internal, items, layoutKey, layers, layout, reading, neighborFocus, observed, positions, response.groups, response.items, response.stubs, vertical]);
  const [nodes, setNodes, onNodesChange] = useNodesState<MapNode>(initial);
  useEffect(() => {
    setNodes(initial);
  }, [initial, setNodes]);
  const [hovered, setHovered] = useState<string | null>(null);
  const [showMiniMap, setShowMiniMap] = useState(false);
  // The Workspace owns the selected relation. A single-relation line has the id of its relation.
  const [previewId, setPreviewId] = useState<string | null>(null);
  const preview = previewId ? relations.find(line => bundleId(line) === previewId) : undefined;
  const selectedEdge = preview ? bundleId(preview) : bundle ? bundleId(bundle) : edge?.id ?? null;
  const [fitView, setFitView] = useState<ReactFlowInstance<MapNode>["fitView"]>();
  const actions = useMemo(() => ({ onOpen, onSelect, onSelectBundle }), [onOpen, onSelect, onSelectBundle]);
  const highlighted = useMemo(() => {
    const active = selectedId ?? hovered;
    if (!relations.length || (!active && !selectedEdge && !relationshipContext)) return null;
    const groups = new Set(response.groups.map(group => group.id));
    const visible = new Set(active ? [active] : []);
    for (const line of relations) {
      if ((active && (isWithin(items, groups, line.source.id, active) || isWithin(items, groups, line.target.id, active)))
        || bundleId(line) === selectedEdge || (relationshipContext && bundleMatchesContext(line, relationshipContext, items))) {
        visible.add(line.source.id);
        visible.add(line.target.id);
      }
    }
    return visible;
  }, [hovered, items, relations, relationshipContext, response.groups, selectedEdge, selectedId]);
  const shownNodes = useMemo<MapNode[]>(() => nodes.map(node => ({
    ...node, selected: node.id === selectedId,
    className: reading && node.id === focusId ? "ak-focus-card" : highlighted && node.type !== "scopeGroup" && !highlighted.has(node.id) ? "ak-wb-context-card" : undefined,
  })), [focusId, highlighted, nodes, reading, selectedId]);
  const byId = useMemo(() => new Map(nodes.map((node) => [node.id, node])), [nodes]);
  // The Inspector can cover the second click or move the card when the map refocuses.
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
    return relations.map(bundle => {
      const { source, target } = bundle;
      const id = bundleId(bundle);
      const matchesContext = Boolean(relationshipContext && bundleMatchesContext(bundle, relationshipContext, items));
      const focused = id === selectedEdge || matchesContext || source.id === active || target.id === active;
      let route = layout.routes.get(id);
      if (moved.has(source.id) || moved.has(target.id)) route = undefined;
      const muted = !focused && (highlighted !== null || (!layers && relations.length > denseRelationLimit));
      return mapEdge(
        bundle, route, focused, muted, inspect,
        violations.has(`${source.id}\u0000${target.id}`), directionFor(bundle),
      );
    });
  }, [byId, directionFor, highlighted, hovered, inspect, items, layers, layout, relationshipContext, selectedEdge, selectedId, violations, relations]);
  const selected = selectedId === null ? undefined : byId.get(selectedId);
  const focusSelected = () => {
    if (!selected || !fitView) return;
    const visible = selected.type === "scopeGroup" ? [selected.id] :
      [selected.id, ...relations.flatMap(({ source, target }) =>
        source.id === selected.id ? [target.id] : target.id === selected.id ? [source.id] : [])];
    const ids = new Set(visible);
    void fitView({ ...fitViewOptions, duration: 180, nodes: nodes.filter(({ id }) => ids.has(id)) });
  };
  return <NodeActions.Provider value={actions}>
    <ReactFlow nodes={shownNodes} edges={edges} onNodesChange={onNodesChange} nodeTypes={mapNodeTypes} edgeTypes={mapEdgeTypes}
      proOptions={{ hideAttribution: true }}
      onInit={(flow) => {
        setFitView(() => flow.fitView);
        onFitGroup((id: string) => {
          const node = flow.getNode(id);
          if (node) void flow.fitView({ ...fitViewOptions, duration: 180, nodes: [node] });
        });
      }}
      nodesConnectable={false} nodesFocusable={false} disableKeyboardA11y deleteKeyCode={null}
      zIndexMode="manual"
      minZoom={0.06} maxZoom={2.5} zoomOnDoubleClick={false}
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
      onMoveEnd={(_, nextViewport) => { if (neighborFocus === "all") onViewportChange?.(nextViewport); }}
      onPaneClick={() => { clearTimeout(pendingClick.current); setPreviewId(null); onSelect(null); }}
      onEdgeClick={(_, edge) => { if (edge.data) inspect(edge.data.bundle); }}>
      {preview && <Panel position="top-right" className="ak-link-preview nodrag nopan nowheel">
        <section role="dialog" aria-label="Published relationship" onKeyDown={event => {
          if (event.key === "Escape") { event.stopPropagation(); closePreview(); }
        }}>
          <button type="button" className="ak-link-close" aria-label="Close relationship" autoFocus onClick={closePreview}>×</button>
          <h3>{itemName(preview.source)} → {itemName(preview.target)}</h3>
          <p>{preview.kind} · {preview.relations.length} published {preview.relations.length === 1 ? "record" : "records"}
            </p>
          <p>{response.scope_chain.at(-1)?.name ?? response.parent} · snapshot {response.snapshot.slice(0, 8)}
            {(!response.scope_complete || response.coverage?.complete !== true || response.coverage?.truncated) && " · incomplete"}</p>
          <ul>{preview.relations.map(record => <li key={record.id}>
            <button type="button" data-relation-id={record.id} onClick={() => { setPreviewId(null); onSelectEdge(record); }}>
              {record.kind} · {record.resolution} · {record.count ?? 1} underlying <span>Inspect evidence →</span>
            </button>
            <details><summary>Published IDs</summary><code>{record.id}</code>
              {record.aggregate_id && <p>Aggregate <code>{record.aggregate_id}</code></p>}</details>
          </li>)}</ul>
          {preview.relations.length > 1 && <button type="button" onClick={() => { setPreviewId(null); onSelectBundle(preview); }}>
            Inspect all records
          </button>}
        </section>
      </Panel>}
      <InitialView focusId={neighborFocus === "all" ? null : focusId} key={`${key}:${facet}:${layout.nodes.length}`} viewport={neighborFocus === "all" ? getViewport?.() : null}
        viewportRestoreKey={viewportRestoreKey} onViewportChange={neighborFocus === "all" ? onViewportChange : undefined} />
      <Background gap={20} color="var(--wb-dot)" />
      <Controls showInteractive={false} fitViewOptions={fitViewOptions}>
        {selected && <button className="react-flow__controls-button" type="button" onClick={focusSelected}
          aria-label="Fit selection and connected items" title="Fit selection and connected items">◎</button>}
        {(nodes.length > 40 || relations.length > denseRelationLimit) &&
          <button className="react-flow__controls-button" type="button" aria-pressed={showMiniMap}
            onClick={() => setShowMiniMap(open => !open)}
            aria-label={showMiniMap ? "Hide minimap" : "Show minimap"}
            title={showMiniMap ? "Hide minimap" : "Show minimap"}>🗺</button>}
      </Controls>
      {showMiniMap && (nodes.length > 40 || relations.length > denseRelationLimit) &&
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
  const entries = useMemo(() => pageItems(response), [response]);
  const { drawn, notDrawn, undrawnReasons } = useMemo(() =>
    selectRelations(response.edges, facet, new Set(entries.keys())), [entries, facet, response.edges]);
  const layers = useMemo(() => layerOverview(response), [response]);
  const collapsed = useMemo(() => new Set(layers?.keys()), [layers]);
  const { lines, internal, stubs } = useMemo(() => {
    const bundles = bundleRelations(entries, response, drawn, collapsed);
    if (props.inventory && bundles.stubs.length) {
      // Keep local collaborators on the first page. Outside links remain inspectable.
      const outside = new Set(bundles.stubs.map(item => item.id));
      const boundary = (line: EdgeBundle) => Number(outside.has(line.source.id) || outside.has(line.target.id));
      bundles.lines.sort((a, b) => boundary(a) - boundary(b));
    }
    return bundles;
  }, [collapsed, drawn, entries, props.inventory, response]);
  const page = useMemo(() => ({ ...(layers ? layerPage(response, layers) : response), stubs }), [layers, response, stubs]);
  const focusMode = facet === "structure" ? "all" : props.neighborFocus ?? "all";
  const focusId = props.neighborAnchor?.id ?? null;
  const activeFocusId = focusMode === "all" ? null : focusId;
  const fileFocus = props.inventory && (page.items.length + stubs.length > (narrow ? 3 : lines.length ? 6 : 4) || lines.length > 8);
  const [chosenAnchor, setChosenAnchor] = useState<string | null>(null);
  const discovery = fileFocus && props.observed && !props.levels && scope.parent === system.id && page.items.every(item => item.kind === "module");
  const overview = discovery && !activeFocusId && !props.selectedId && !chosenAnchor && !props.edge && !props.bundle && !props.relationshipContext;
  const stage = useRef<HTMLDivElement>(null);
  const [capacity, setCapacity] = useState(4);
  useEffect(() => {
    if (!props.inventory || !stage.current) return;
    const observer = new ResizeObserver(([entry]) => {
      // Allow for the folder header and gutters at readable zoom.
      const { width, height } = entry.contentRect;
      setCapacity(Math.max(1, Math.min(width < 760 ? 2 : 5, Math.floor((height - 72) / 96))));
    });
    observer.observe(stage.current);
    return () => observer.disconnect();
  }, [props.inventory, overview]);
  const dense = fileFocus || (lines.length > denseRelationLimit && !layers && internal.size === 0);
  const [wholeMap, setWholeMap] = useState(false);
  const anchors = useMemo(() => {
    if (!dense) return [];
    const candidates = connectionAnchors(lines, page.items);
    if (!fileFocus) return candidates;
    const local = new Set(page.items.map(item => item.id));
    return candidates.filter(({ item }) => local.has(item.id));
  }, [dense, fileFocus, lines, page.items]);
  const anchor = activeFocusId ?? [props.selectedId, chosenAnchor].find(id => anchors.some(({ item }) => item.id === id))
    ?? anchors.find(({ item }) => !item.stub)?.item.id ?? anchors[0]?.item.id ?? null;
  const anchorItem = anchor ? entries.get(anchor) : undefined;
  const reading = dense && (fileFocus || !wholeMap) && !!anchor;
  function chooseAnchor(id: string | null) {
    setChosenAnchor(id);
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
  const { graph: input, vertical } = useMemo(() => buildLayoutGraph(focused.page, focused.lines, collapsed, narrow), [collapsed, focused, narrow]);
  const empty = !input.children?.length;
  const evidenceOnly = facet !== "structure" && !drawn.length;
  const layout = usePlacement(empty || overview ? null : input);
  const [fitGroup, setFitGroup] = useState<((id: string) => void) | null>(null);
  const grouped = layers !== null || lines.length !== drawn.length;
  const showFitGroup = !fileFocus && page.groups.length > 1 && (facet === "structure" || layers || lines.length > denseRelationLimit);
  const activeFacet = facets.find(entry => entry.id === facet);
  const facetLabel = activeFacet?.label ?? facet;
  const underlyingSites = drawn.reduce((total, edge) => total + (edge.count ?? 1), 0);
  const untargetedSites = response.edges.reduce((total, edge) => (
    edge.target === null && activeFacet?.kinds.includes(edge.kind)
      ? total + (edge.count ?? 1)
      : total
  ), 0);
  const emptyInfo = drawn.length === 0
    ? emptyFacetInfo(facet, response, props.hasScan, untargetedSites, notDrawn.publisher)
    : null;
  const zeroHint = drawn.length > 0 ? null
    : emptyInfo ? `${emptyInfo.reason} (${emptyInfo.detail})`
    : "no local edges";
  const truncatedScope = !response.scope_complete || response.scope_truncated === true || response.coverage?.complete === false || response.coverage?.truncated === true;
  const omittedByFilter = lines.length - anchored.lines.length;
  const internalCount = [...internal.values()].reduce((total, bundles) => total + bundles.length, 0);
  const shownInternal = [...focused.internal.values()].reduce((total, bundles) => total + bundles.length, 0);
  const [limit, setLimit] = useState({ facet, count: 25 });
  let evidence = null;
  if (evidenceOnly && activeFacet) {
    const records = response.edges.filter(edge => activeFacet.kinds.includes(edge.kind));
    const count = limit.facet === facet ? limit.count : 25;
    evidence = <details className="ak-evidence-list" open={empty}>
      <summary>{facetLabel} · {records.length} records without a drawable connection</summary>
      <section className="ak-inventory" aria-label="Relationship evidence">
      <section className="ak-inventory-section">
        <h3>{facetLabel} · {records.length} records</h3>
        <div className="ak-wb-page-count">{zeroHint}
          {emptyInfo?.actionTarget && emptyInfo.actionLabel && <button type="button" className="ak-wb-facet-link"
            onClick={() => props.onOpen(emptyInfo.actionTarget!)}>{emptyInfo.actionLabel}</button>}
        </div>
        <ul>{records.slice(0, count).map(record =>
          <li key={record.id}><button type="button" className="ak-inventory-item" data-relation-id={record.id}
            onClick={() => props.onSelectEdge(record)}>
            <span>{record.source_display_name ?? record.source_name ?? record.source} → {record.target_display_name ?? record.target_name ?? record.target ?? "Unresolved"}</span>
            <small>{record.scope_class} · {record.reason ?? record.resolution}</small>
          </button></li>)}</ul>
        {records.length > count && <button type="button" onClick={() => setLimit({ facet, count: count + 25 })}>
          Show more ({records.length - count} remaining)</button>}
      </section>
    </section></details>;
  }
  if (overview) return <>{evidence}<DiscoveryOverview response={scope} onFocus={chooseAnchor} /></>;
  return <>
    {evidence}
    {dense && <div className="ak-connection-toolbar" role="group" aria-label="Connection view">
      {discovery && <button type="button" onClick={() => chooseAnchor(null)}>Back to System overview</button>}
      {reading && <>
        {fileFocus ? <strong>{anchorItem ? fileLabel(anchorItem) : null}</strong>
          : <label>Focus <select aria-label="Connection anchor" value={anchor ?? ""} onChange={event => {
          const item = anchors.find(({ item }) => item.id === event.currentTarget.value)?.item;
          if (item) chooseAnchor(item.id);
        }}>{anchors.map(({ item, count }) => <option key={item.id} value={item.id}>{itemName(item)} ({count})</option>)}</select></label>}
        {fileFocus && !anchored.lines.length ? <span>{facet === "structure" ? "Folder contents" : "No visible links for this file"}</span> : <span aria-live="polite">{anchored.lines.length ? `${offset + 1}–${offset + focused.lines.length}` : "0"} of {anchored.lines.length} connections</span>}
        {anchored.lines.length > chunkSize && <>
          <button type="button" aria-label="Previous connections" disabled={offset === 0} onClick={() => setChunk({ anchor: anchor!, offset: Math.max(0, offset - chunkSize) })}>←</button>
          <button type="button" aria-label="Next connections" disabled={offset + chunkSize >= anchored.lines.length} onClick={() => setChunk({ anchor: anchor!, offset: offset + chunkSize })}>→</button>
        </>}
      </>}
      {!fileFocus && <button type="button" onClick={() => setWholeMap(value => !value)}>{wholeMap ? "Focus connections" : focusMode === "all" ? `Full diagram (${lines.length})` : `All filtered connections (${anchored.lines.length})`}</button>}
    </div>}
    {!evidenceOnly && (facet !== "structure" || showFitGroup) && <div className="ak-wb-page-count">
      {facet !== "structure" && <details className="ak-relation-counts">
        <summary>{focused.lines.length} {focusMode === "all" && !reading ? "lines" : `of ${lines.length} lines`}
          {truncatedScope ? " · incomplete scope" : ""}</summary><span>
        {facetLabel} facet ({response.parent === system.id ? "system scope" : "component scope"}): {zeroHint ?? <>
          {focusMode !== "all" ? `${lines.length.toLocaleString()} lines on the full page`
            : facet === "imports"
            ? `${lines.length.toLocaleString()} ${reading ? "scope relationships" : "drawn relationships"} (${drawn.length.toLocaleString()} published import records)`
            : <>
              {drawn.length.toLocaleString()} {grouped
                ? facet === "declared" ? "permitted dependencies" : "drawn relationships"
                : layout || empty ? "drawn relationships" : "in this facet"}
              {` (${underlyingSites.toLocaleString()} underlying sites)`}
              {grouped && layout && ` (${lines.length.toLocaleString()} ${lines.length === 1 ? "line" : "lines"})`}
            </>}
        </>}
        {reading ? ` · ${focused.lines.length} on this page · ${anchored.lines.length - focused.lines.length} on other pages · ${omittedByFilter} outside ${focusMode === "all" ? "this neighborhood" : "the selected direction and anchor"}`
          : focusMode !== "all" && ` · ${focused.lines.length.toLocaleString()} visible lines · ${omittedByFilter.toLocaleString()} hidden by ${focusMode} filter`}
        {focusMode !== "all" && internalCount > 0 && ` · ${shownInternal.toLocaleString()} visible internal bundles · ${(internalCount - shownInternal).toLocaleString()} hidden`}
        {" · "}{notDrawn.otherFacet.toLocaleString()} in other facets
        {notDrawn.missingEndpoint > 0 && ` · ${notDrawn.missingEndpoint.toLocaleString()} omitted (endpoint off page)`}
        {untargetedSites > 0 && ` · ${untargetedSites.toLocaleString()} sites without a linked target`}
        {truncatedScope && " · truncated"}
      </span></details>}
      {emptyInfo?.actionTarget && emptyInfo.actionLabel && <button type="button" className="ak-wb-facet-link"
        onClick={() => props.onOpen(emptyInfo.actionTarget!)}>{emptyInfo.actionLabel}</button>}
      {notDrawn.publisher > 0 && <details className="ak-wb-outside ak-wb-undrawn">
        <summary>{notDrawn.publisher.toLocaleString()} not drawn in this facet</summary>
        <dl>{Array.from(undrawnReasons, ([reason, count]) => <div key={reason}>
          <dt>{reason}</dt><dd>{count.toLocaleString()}</dd>
        </div>)}</dl>
      </details>}
      {showFitGroup && <select className="ak-wb-fit-group" aria-label="Fit group"
        value={page.groups.some(group => group.id === props.selectedId) ? (props.selectedId ?? "") : ""}
        onChange={(event) => {
          const id = event.currentTarget.value;
          const group = page.groups.find(candidate => candidate.id === id);
          if (!group) return;
          props.onSelect(group);
          fitGroup?.(id);
        }}>
        <option value="" disabled>Fit group</option>
        {page.groups.map(group => <option key={group.id} value={group.id}>{itemName(group)}</option>)}
      </select>}
    </div>}
    <div className="ak-map-content">
    {fileFocus && anchor && <ModuleNavigator items={page.items} anchor={anchor} onFocus={chooseAnchor} />}
    <div ref={stage} className="ak-wb-stage" data-connection-focus={reading || undefined}>
      {empty ? <p className="ak-wb-state">{truncatedScope ? "No items published for this incomplete scope." : "No items in this scope."}</p>
        : layout === undefined ? <p className="ak-wb-state" role="status">Arranging the diagram…</p>
        : layout ? <Diagram key={reading ? `connections:${anchor}:${mode}:${offset}:${chunkSize}` : focusMode === "all" ? "all" : `${focusMode}:${focusId ?? "boundary"}`} {...props} response={focused.page} layout={layout}
          relations={focused.lines} internal={focused.internal} layers={layers} focusId={reading ? anchor : focusId} neighborFocus={mode}
          vertical={vertical} onFitGroup={(fit) => setFitGroup(() => fit)} />
        : <p className="ak-wb-state" role="alert">The diagram layout failed.</p>}
    </div></div>
  </>;
}
