import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Background, Controls, MiniMap, Panel, ReactFlow, useNodesState, type ReactFlowInstance, type XYPosition,
} from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../app/contracts.js";
import { itemName, moduleLabels } from "./card-details.js";
import { mapEdge, mapEdgeTypes } from "./edges.js";
import { layerOverview, layerPage } from "./layers.js";
import { buildLayoutGraph, denseRelationLimit, packMap, packedRoute, pageItems } from "./layout.js";
import { readLayout } from "../uml/placement.js";
import { mapNodeTypes, NodeActions, type MapNode } from "./nodes.js";
import { bundleId, bundleRelations, selectRelations } from "./relations.js";

type PageProps = Omit<WhiteboardProps, "artifact"> & { observed: boolean };
type Layout = ReturnType<typeof readLayout>;
const savedPositions = new Map<string, Map<string, XYPosition>>();
const fitViewOptions = { padding: 0.13, maxZoom: 1.15 };

function Diagram({
  layout, response, relations, internal, layers, selectedId, onOpen, onSelect, onSelectEdge, onSelectBundle, observed, vertical,
}: PageProps & {
  layout: Layout; relations: readonly EdgeBundle[];
  internal: ReadonlyMap<string, readonly EdgeBundle[]>;
  layers: ReturnType<typeof layerOverview>;
  vertical: boolean;
}) {
  const key = `${response.snapshot}:${response.parent}`;
  const items = useMemo(() => pageItems(response), [response]);
  const packed = packMap(response, relations.length);
  const initial = useMemo(() => {
    const groups = new Set(response.groups.map((group) => group.id));
    const outside = new Set(response.stubs.map(item => item.id));
    const labels = packed ? moduleLabels(response.items) : undefined;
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
      const saved = savedPositions.get(key)?.get(id);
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
          item, observed, vertical, outside: outside.has(id), internal: internal.get(id), label: labels?.get(id),
        } }];
    });
  }, [internal, items, key, layers, layout, observed, packed, response.groups, response.items, response.stubs, vertical]);
  const [nodes, , onNodesChange] = useNodesState<MapNode>(initial);
  const [hovered, setHovered] = useState<string | null>(null);
  const [selectedEdge, setSelectedEdge] = useState<string | null>(null);
  const [fitView, setFitView] = useState<ReactFlowInstance<MapNode>["fitView"]>();
  const actions = useMemo(() => ({ onOpen, onSelect, onSelectBundle }), [onOpen, onSelect, onSelectBundle]);
  const shownNodes = useMemo<MapNode[]>(() =>
    nodes.map(node => ({ ...node, selected: node.id === selectedId })), [nodes, selectedId]);
  const byId = useMemo(() => new Map(nodes.map((node) => [node.id, node])), [nodes]);
  const inspect = useCallback((bundle: EdgeBundle) => {
    setSelectedEdge(bundleId(bundle));
    if (bundle.relations.length === 1) onSelectEdge(bundle.relations[0]);
    else onSelectBundle(bundle);
  }, [onSelectBundle, onSelectEdge]);
  const edges = useMemo(() => {
    const moved = new Set<string>();
    const placed = new Map(layout.nodes.map(node => [node.id, node]));
    for (const { id, position, parentId } of layout.nodes) {
      const current = byId.get(id)?.position;
      if (current?.x !== position.x || current?.y !== position.y || (parentId && moved.has(parentId))) moved.add(id);
    }
    const active = selectedId ?? hovered;
    return relations.map((bundle, index) => {
      const { source, target } = bundle;
      const id = bundleId(bundle);
      const focused = id === selectedEdge || source.id === active || target.id === active;
      const start = placed.get(source.id);
      const end = placed.get(target.id);
      let route = layout.routes.get(id);
      if (moved.has(source.id) || moved.has(target.id)) route = undefined;
      else if (packed && start && end) route = packedRoute(start, end, index);
      const muted = !focused && ((active !== null && relations.length > denseRelationLimit) ||
        (!layers && relations.length > denseRelationLimit));
      return mapEdge(bundle, route, focused, muted, inspect);
    });
  }, [byId, hovered, inspect, layers, layout, packed, relations, selectedEdge, selectedId]);
  const selected = selectedId === null ? undefined : byId.get(selectedId);
  const groups = nodes.filter(({ type }) => type === "scopeGroup");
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
      onInit={(flow) => setFitView(() => flow.fitView)}
      nodesConnectable={false} nodesFocusable={false} disableKeyboardA11y deleteKeyCode={null}
      zIndexMode="manual"
      fitView fitViewOptions={fitViewOptions} minZoom={0.06} maxZoom={2.5} zoomOnDoubleClick={false}
      onNodeClick={(_, node) => { setSelectedEdge(null); onSelect(node.data.item); }}
      onNodeDoubleClick={(_, node) => onOpen(node.data.item)}
      onNodeMouseEnter={(_, node) => setHovered(node.id)}
      onNodeMouseLeave={() => setHovered(null)}
      onNodeDragStop={(_, node) => {
        const page = savedPositions.get(key) ?? new Map<string, XYPosition>();
        page.set(node.id, node.position);
        savedPositions.set(key, page);
      }}
      onPaneClick={() => { setSelectedEdge(null); onSelect(null); }}
      onEdgeClick={(_, edge) => { if (edge.data) inspect(edge.data.bundle); }}>
      <Background gap={20} color="#344557" />
      {(layers || relations.length > denseRelationLimit) && groups.length > 1 && <Panel position={layers ? "top-right" : "top-left"}>
        <select className="ak-wb-fit-group" aria-label="Fit group" value={selected?.type === "scopeGroup" ? selected.id : ""}
          onChange={(event) => {
            const group = byId.get(event.currentTarget.value);
            if (!group || !fitView) return;
            onSelect(group.data.item);
            void fitView({ ...fitViewOptions, duration: 180, nodes: [group] });
          }}>
          <option value="" disabled>Fit group</option>
          {groups.map(({ id, data }) => <option key={id} value={id}>{itemName(data.item)}</option>)}
        </select>
      </Panel>}
      <Controls showInteractive={false}>
        {selected && <button className="react-flow__controls-button" type="button" onClick={focusSelected}
          aria-label="Fit selection and connected items" title="Fit selection and connected items">◎</button>}
      </Controls>
      {(nodes.length > 40 || relations.length > denseRelationLimit) &&
        <MiniMap pannable zoomable nodeColor="#52718b" maskColor="#101923b3" style={{ width: 150, height: 100 }} />}
    </ReactFlow>
  </NodeActions.Provider>;
}

export function MapDiagram(props: PageProps) {
  const { response, facet } = props;
  const entries = useMemo(() => pageItems(response), [response]);
  const { drawn, notDrawn, undrawnReasons } = useMemo(() =>
    selectRelations(response.edges, facet, new Set(entries.keys())), [entries, facet, response.edges]);
  const layers = useMemo(() => layerOverview(response), [response]);
  const collapsed = useMemo(() => new Set(layers?.keys()), [layers]);
  const { lines, internal, stubs } = useMemo(() =>
    bundleRelations(entries, response, drawn, collapsed), [collapsed, drawn, entries, response]);
  const page = useMemo(() => ({ ...(layers ? layerPage(response, layers) : response), stubs }), [layers, response, stubs]);
  const { graph: input, vertical } = useMemo(() => buildLayoutGraph(page, lines, collapsed), [collapsed, lines, page]);
  const empty = !input.children?.length;
  const [result, setResult] = useState<{ input: typeof input; layout: Layout | null }>();
  useEffect(() => {
    if (empty) return;
    let active = true;
    async function place() {
      try {
        const graph = await window.ArchkeelReportPlacement.layout(input);
        if (active) setResult({ input, layout: readLayout(graph) });
      } catch {
        if (active) setResult({ input, layout: null });
      }
    }
    void place();
    return () => { active = false; };
  }, [empty, input]);
  const layout = result?.input === input ? result.layout : undefined;
  const grouped = layers !== null || lines.length !== drawn.length;
  return <>
    <div className="ak-wb-page-count">
      {drawn.length.toLocaleString()} {grouped
        ? facet === "declared" ? "permitted dependencies" : "relations in this facet"
        : layout || empty ? "drawn" : "in this facet"}
      {grouped && layout && ` · ${lines.length.toLocaleString()} ${lines.length === 1 ? "line" : "lines"}`}
      {" · "}{notDrawn.otherFacet.toLocaleString()} outside this facet
      {notDrawn.missingEndpoint > 0 && ` · ${notDrawn.missingEndpoint.toLocaleString()} with an endpoint off this page`}
      {notDrawn.publisher > 0 && <details className="ak-wb-outside ak-wb-undrawn">
        <summary>{notDrawn.publisher.toLocaleString()} not drawn by the publisher in this facet</summary>
        <dl>{Array.from(undrawnReasons, ([reason, count]) => <div key={reason}>
          <dt>{reason}</dt><dd>{count.toLocaleString()}</dd>
        </div>)}</dl>
      </details>}
    </div>
    <div className="ak-wb-stage">
      {empty ? <p className="ak-wb-state">No items in this scope.</p>
        : layout === undefined ? <p className="ak-wb-state" role="status">Arranging the diagram…</p>
        : layout ? <Diagram {...props} response={page} layout={layout} relations={lines} internal={internal} layers={layers}
          vertical={vertical} />
        : <p className="ak-wb-state" role="alert">The diagram layout failed.</p>}
    </div>
  </>;
}
