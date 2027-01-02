import { useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { Background, Controls, MiniMap, ReactFlow, useNodesState, type ReactFlowInstance } from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import type { StudioItem } from "../model/studio-model.js";
import { ViolationContext } from "../workspace/violation-context.js";
import {
  fitViewOptions, InitialView, LinkPreviewPanel, VisibilityTracker, type CardVisibility, type FitRequest,
} from "./diagram-controls.js";
import { mapEdge, mapEdgeTypes } from "./edges.js";
import type { layerOverview } from "./layers.js";
import { isWithin, pageItems, type LayoutOrientation } from "./layout.js";
import { isDenseRelationCount, type Placement } from "../uml/placement.js";
import { buildMapNodes, groupZDepths, mapNodeTypes, NodeActions, type MapNode } from "./nodes.js";
import { bundleId } from "./relations.js";

export type DiagramPageProps = Omit<WhiteboardProps, "artifact"> & { observed: boolean; hasScan: boolean };

export function DiagramCanvas({
  layout, layoutOrientation, layoutFresh, response, facet, levels, relations, internal, layers,
  collapsedSet, loadingIds, expandErrors, selectedId, onOpen, onSelect, onSelectEdge, onSelectBundle,
  onToggleExpand, observed, vertical, positions, onMove, edge, bundle, matchesBundle,
  neighborFocus = "all", onFitGroup, getViewport, viewportRestoreKey, historyRestoreKey,
  restoredViewport, onViewportChange, focusId, fitRequest, onFitApplied, matchingIds, hasSearch, onVisibilityChange,
}: DiagramPageProps & {
  layout: Placement;
  layoutOrientation: LayoutOrientation;
  layoutFresh: boolean;
  relations: readonly EdgeBundle[];
  internal: ReadonlyMap<string, readonly EdgeBundle[]>;
  layers: ReturnType<typeof layerOverview>;
  collapsedSet: ReadonlySet<string>;
  loadingIds: ReadonlySet<string>;
  expandErrors: Readonly<Record<string, string>>;
  vertical: boolean;
  focusId: string | null;
  onToggleExpand: (item: StudioItem, expand: boolean) => void;
  onFitGroup: (fit: ((id: string) => void) | null) => void;
  historyRestoreKey: number;
  restoredViewport: { x: number; y: number; zoom: number } | null;
  fitRequest: FitRequest | null;
  onFitApplied?: (seq: number) => void;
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
  const [committedLayout, setCommittedLayout] = useState<{ layout: Placement; orientation: LayoutOrientation }>(
    () => ({ layout, orientation: layoutOrientation }),
  );
  useEffect(() => {
    setNodes(initial);
    setCommittedLayout({ layout, orientation: layoutOrientation });
  }, [initial, layout, layoutOrientation, setNodes]);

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
    ...node,
    selected: node.id === selectedId,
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
  const { edgeBaseZ } = useMemo(
    () => groupZDepths(response.groups, response.parent),
    [response.groups, response.parent],
  );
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
      return mapEdge(line, route, focused, muted, inspect, violations.has(`${source.id}\u0000${target.id}`), directionFor(line), edgeBaseZ);
    });
  }, [byId, directionFor, edgeBaseZ, highlighted, hovered, inspect, layers, layout, matching, selectedEdge, selectedId, violations, relations]);
  const selected = selectedId === null ? undefined : byId.get(selectedId);
  const focusSelected = () => {
    if (!selected || !fitView) return;
    const visible = selected.type === "scopeGroup" ? [selected.id] :
      [selected.id, ...relations.flatMap(({ source, target }) =>
        source.id === selected.id ? [target.id] : target.id === selected.id ? [source.id] : [])];
    const ids = new Set(visible);
    void fitView({ ...fitViewOptions, duration: 180, nodes: nodes.filter(({ id }) => ids.has(id)) });
  };
  const effectiveViewport = getViewport ? getViewport() : (historyRestoreKey > 0 ? restoredViewport : null);
  const fitReady =
    fitRequest?.kind === "orientation"
      ? layoutFresh && committedLayout.layout === layout && committedLayout.orientation === fitRequest.targetOrientation
      : fitRequest?.kind === "matches"
        ? layoutFresh && committedLayout.layout === layout
        : true;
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
        viewportRestoreKey={viewportRestoreKey ?? 0}
        historyRestoreKey={historyRestoreKey}
        fitRequest={fitRequest}
        fitReady={fitReady}
        onFitApplied={onFitApplied}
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
