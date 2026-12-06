import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { useCallback, useEffect, useMemo, useState } from "react";
import { Background, Controls, MiniMap, Panel, ReactFlow, useNodesState, } from "@xyflow/react";
import { itemName, moduleLabels } from "./card-details.js";
import { mapEdge, mapEdgeTypes } from "./edges.js";
import { layerOverview, layerPage } from "./layers.js";
import { buildLayoutGraph, denseRelationLimit, packMap, packedRoute, pageItems, readLayout } from "./layout.js";
import { mapNodeTypes, NodeActions } from "./nodes.js";
import { bundleId, bundleRelations, selectRelations } from "./relations.js";
const savedPositions = new Map();
const fitViewOptions = { padding: 0.13, maxZoom: 1.15 };
function Diagram({ layout, response, relations, internal, layers, selectedId, onOpen, onSelect, onSelectEdge, onSelectBundle, observed, vertical, }) {
    const key = `${response.snapshot}:${response.parent}`;
    const items = useMemo(() => pageItems(response), [response]);
    const packed = packMap(response, relations.length);
    const initial = useMemo(() => {
        const groups = new Set(response.groups.map((group) => group.id));
        const outside = new Set(response.stubs.map(item => item.id));
        const labels = packed ? moduleLabels(response.items) : undefined;
        const placed = new Map(layout.nodes.map((node) => [node.id, node]));
        const childCounts = new Map();
        for (const { id, parentId } of layout.nodes) {
            if (parentId && !groups.has(id))
                childCounts.set(parentId, (childCounts.get(parentId) ?? 0) + 1);
        }
        return layout.nodes.flatMap(({ id, parentId, position, width, height }) => {
            const item = items.get(id);
            if (!item)
                return [];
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
    const [nodes, , onNodesChange] = useNodesState(initial);
    const [hovered, setHovered] = useState(null);
    const [selectedEdge, setSelectedEdge] = useState(null);
    const [fitView, setFitView] = useState();
    const actions = useMemo(() => ({ onOpen, onSelect, onSelectBundle }), [onOpen, onSelect, onSelectBundle]);
    const shownNodes = useMemo(() => nodes.map(node => ({ ...node, selected: node.id === selectedId })), [nodes, selectedId]);
    const byId = useMemo(() => new Map(nodes.map((node) => [node.id, node])), [nodes]);
    const inspect = useCallback((bundle) => {
        setSelectedEdge(bundleId(bundle));
        if (bundle.relations.length === 1)
            onSelectEdge(bundle.relations[0]);
        else
            onSelectBundle(bundle);
    }, [onSelectBundle, onSelectEdge]);
    const edges = useMemo(() => {
        const moved = new Set();
        const placed = new Map(layout.nodes.map(node => [node.id, node]));
        for (const { id, position, parentId } of layout.nodes) {
            const current = byId.get(id)?.position;
            if (current?.x !== position.x || current?.y !== position.y || (parentId && moved.has(parentId)))
                moved.add(id);
        }
        const active = selectedId ?? hovered;
        return relations.map((bundle, index) => {
            const { source, target } = bundle;
            const id = bundleId(bundle);
            const focused = id === selectedEdge || source.id === active || target.id === active;
            const start = placed.get(source.id);
            const end = placed.get(target.id);
            let route = layout.routes.get(id);
            if (moved.has(source.id) || moved.has(target.id))
                route = undefined;
            else if (packed && start && end)
                route = packedRoute(start, end, index);
            const muted = !focused && ((active !== null && relations.length > denseRelationLimit) ||
                (!layers && relations.length > denseRelationLimit));
            return mapEdge(bundle, route, focused, muted, inspect);
        });
    }, [byId, hovered, inspect, layers, layout, packed, relations, selectedEdge, selectedId]);
    const selected = selectedId === null ? undefined : byId.get(selectedId);
    const groups = nodes.filter(({ type }) => type === "scopeGroup");
    const focusSelected = () => {
        if (!selected || !fitView)
            return;
        const visible = selected.type === "scopeGroup" ? [selected.id] :
            [selected.id, ...relations.flatMap(({ source, target }) => source.id === selected.id ? [target.id] : target.id === selected.id ? [source.id] : [])];
        const ids = new Set(visible);
        void fitView({ ...fitViewOptions, duration: 180, nodes: nodes.filter(({ id }) => ids.has(id)) });
    };
    return _jsx(NodeActions.Provider, { value: actions, children: _jsxs(ReactFlow, { nodes: shownNodes, edges: edges, onNodesChange: onNodesChange, nodeTypes: mapNodeTypes, edgeTypes: mapEdgeTypes, onInit: (flow) => setFitView(() => flow.fitView), nodesConnectable: false, nodesFocusable: false, disableKeyboardA11y: true, deleteKeyCode: null, zIndexMode: "manual", fitView: true, fitViewOptions: fitViewOptions, minZoom: 0.06, maxZoom: 2.5, zoomOnDoubleClick: false, onNodeClick: (_, node) => { setSelectedEdge(null); onSelect(node.data.item); }, onNodeDoubleClick: (_, node) => onOpen(node.data.item), onNodeMouseEnter: (_, node) => setHovered(node.id), onNodeMouseLeave: () => setHovered(null), onNodeDragStop: (_, node) => {
                const page = savedPositions.get(key) ?? new Map();
                page.set(node.id, node.position);
                savedPositions.set(key, page);
            }, onPaneClick: () => { setSelectedEdge(null); onSelect(null); }, onEdgeClick: (_, edge) => { if (edge.data)
                inspect(edge.data.bundle); }, children: [_jsx(Background, { gap: 20, color: "#344557" }), (layers || relations.length > denseRelationLimit) && groups.length > 1 && _jsx(Panel, { position: layers ? "top-right" : "top-left", children: _jsxs("select", { className: "ak-wb-fit-group", "aria-label": "Fit group", value: selected?.type === "scopeGroup" ? selected.id : "", onChange: (event) => {
                            const group = byId.get(event.currentTarget.value);
                            if (!group || !fitView)
                                return;
                            onSelect(group.data.item);
                            void fitView({ ...fitViewOptions, duration: 180, nodes: [group] });
                        }, children: [_jsx("option", { value: "", disabled: true, children: "Fit group" }), groups.map(({ id, data }) => _jsx("option", { value: id, children: itemName(data.item) }, id))] }) }), _jsx(Controls, { showInteractive: false, children: selected && _jsx("button", { className: "react-flow__controls-button", type: "button", onClick: focusSelected, "aria-label": "Fit selection and connected items", title: "Fit selection and connected items", children: "\u25CE" }) }), (nodes.length > 40 || relations.length > denseRelationLimit) &&
                    _jsx(MiniMap, { pannable: true, zoomable: true, nodeColor: "#52718b", maskColor: "#101923b3", style: { width: 150, height: 100 } })] }) });
}
export function MapDiagram(props) {
    const { response, facet } = props;
    const entries = useMemo(() => pageItems(response), [response]);
    const { drawn, notDrawn, undrawnReasons } = useMemo(() => selectRelations(response.edges, facet, new Set(entries.keys())), [entries, facet, response.edges]);
    const layers = useMemo(() => layerOverview(response), [response]);
    const collapsed = useMemo(() => new Set(layers?.keys()), [layers]);
    const { lines, internal, stubs } = useMemo(() => bundleRelations(entries, response, drawn, collapsed), [collapsed, drawn, entries, response]);
    const page = useMemo(() => ({ ...(layers ? layerPage(response, layers) : response), stubs }), [layers, response, stubs]);
    const { graph: input, vertical } = useMemo(() => buildLayoutGraph(page, lines, collapsed), [collapsed, lines, page]);
    const empty = !input.children?.length;
    const [result, setResult] = useState();
    useEffect(() => {
        if (empty)
            return;
        let active = true;
        async function place() {
            try {
                const graph = await window.ArchkeelReportPlacement.layout(input);
                if (active)
                    setResult({ input, layout: readLayout(graph) });
            }
            catch {
                if (active)
                    setResult({ input, layout: null });
            }
        }
        void place();
        return () => { active = false; };
    }, [empty, input]);
    const layout = result?.input === input ? result.layout : undefined;
    const grouped = layers !== null || lines.length !== drawn.length;
    return _jsxs(_Fragment, { children: [_jsxs("div", { className: "ak-wb-page-count", children: [drawn.length.toLocaleString(), " ", grouped
                        ? facet === "declared" ? "permitted dependencies" : "relations in this facet"
                        : layout || empty ? "drawn" : "in this facet", grouped && layout && ` · ${lines.length.toLocaleString()} ${lines.length === 1 ? "line" : "lines"}`, " · ", notDrawn.otherFacet.toLocaleString(), " outside this facet", notDrawn.missingEndpoint > 0 && ` · ${notDrawn.missingEndpoint.toLocaleString()} with an endpoint off this page`, notDrawn.publisher > 0 && _jsxs("details", { className: "ak-wb-outside ak-wb-undrawn", children: [_jsxs("summary", { children: [notDrawn.publisher.toLocaleString(), " not drawn by the publisher in this facet"] }), _jsx("dl", { children: Array.from(undrawnReasons, ([reason, count]) => _jsxs("div", { children: [_jsx("dt", { children: reason }), _jsx("dd", { children: count.toLocaleString() })] }, reason)) })] })] }), _jsx("div", { className: "ak-wb-stage", children: empty ? _jsx("p", { className: "ak-wb-state", children: "No items in this scope." })
                    : layout === undefined ? _jsx("p", { className: "ak-wb-state", role: "status", children: "Arranging the diagram\u2026" })
                        : layout ? _jsx(Diagram, { ...props, response: page, layout: layout, relations: lines, internal: internal, layers: layers, vertical: vertical })
                            : _jsx("p", { className: "ak-wb-state", role: "alert", children: "The diagram layout failed." }) })] });
}
