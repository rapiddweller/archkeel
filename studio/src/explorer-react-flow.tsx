import { createRoot, type Root } from "react-dom/client";
import {
  Background, Controls, Handle, MarkerType, Position, ReactFlow,
  useEdgesState, useNodesState, type Edge, type Node, type NodeProps,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import "./explorer-react-flow.css";
import type { MapEdge, MapResponse, StudioItem } from "./studio-model.js";
import { element } from "./studio-dom.js";

type ComponentNode = Node<{ item: StudioItem }, "component">;
type GroupNode = Node<{ label: string }, "group">;
type DiagramNode = ComponentNode | GroupNode;
type DiagramEdge = Edge<{ relation: MapEdge }>;
interface Actions {
  open(item: StudioItem): Promise<void>;
  select(item: StudioItem): Promise<void>;
  showEvidence(edge: MapEdge): Promise<void>;
  showError(error: unknown): void;
}

function Component({ data }: NodeProps<ComponentNode>) {
  const { item } = data;
  return <div className={`flow-component${item.is_planned ? " planned" : ""}`}>
    <Handle type="target" position={Position.Left} />
    <div className="uml-stereotype">«component»{item.is_planned ? " · planned" : ""}</div>
    <strong className="uml-name">{item.display_name ?? item.name}</strong>
    {!!item.public_names?.length && <div className="flow-names-label">Published names · kind not established</div>}
    {(item.public_names ?? []).map((name) => <div key={name.identity} className="flow-name">{name.display_name}</div>)}
    {Array.isArray(item.planned) && item.planned.length > 0 && <div className="flow-names-label">Planned names · kind not established</div>}
    {(Array.isArray(item.planned) ? item.planned : []).map((name) => <div key={name} className="flow-name">{name}</div>)}
    <Handle type="source" position={Position.Right} />
  </div>;
}

function Group({ data }: NodeProps<GroupNode>) {
  return <div className="flow-group">{data.label}</div>;
}

const nodeTypes = { component: Component, group: Group };
const positions = new Map<string, Map<string, { x: number; y: number }>>();

declare global {
  interface Window {
    ArchkeelReportPlacement: { layout(graph: import("elkjs").ElkNode): Promise<import("elkjs").ElkNode> };
  }
}

export async function prepareTargetFlow(response: MapResponse): Promise<DiagramNode[]> {
  const groups = new Map(response.groups.map((group) => [group.id, group]));
  const children = [...response.groups, ...response.items];
  const ids = new Set(children.map((item) => item.id));
  const branch = (parent: string): import("elkjs").ElkNode[] => children
    .filter((item) => (groups.has(item.parent ?? "") ? item.parent : response.parent) === parent)
    .map((item) => groups.has(item.id)
      ? { id: item.id, children: branch(item.id), layoutOptions: { "elk.padding": "[top=40,left=20,bottom=20,right=20]" } }
      : { id: item.id, width: 220, height: 100 + 20 * ((item.public_names?.length ?? 0) + (Array.isArray(item.planned) ? item.planned.length : 0)) });
  const graph = await window.ArchkeelReportPlacement.layout({
    id: response.parent,
    layoutOptions: { "elk.algorithm": "layered", "elk.direction": "RIGHT", "elk.hierarchyHandling": "INCLUDE_CHILDREN" },
    children: branch(response.parent),
    edges: response.edges.flatMap((edge) =>
      edge.drawn && edge.target !== null && ids.has(edge.source) && ids.has(edge.target)
        ? [{ id: edge.id, sources: [edge.source], targets: [edge.target] }] : []),
  });
  const nodes: DiagramNode[] = [];
  function visit(entries: import("elkjs").ElkNode[], parentId?: string) {
    for (const entry of entries) {
      const item = children.find((candidate) => candidate.id === entry.id);
      if (!item) continue;
      const position = { x: entry.x ?? 0, y: entry.y ?? 0 };
      if (groups.has(item.id)) {
        nodes.push({ id: item.id, type: "group", position, parentId, data: { label: item.display_name ?? item.name },
          style: { width: entry.width, height: entry.height }, draggable: true });
        visit(entry.children ?? [], item.id);
      } else {
        nodes.push({ id: item.id, type: "component", position, parentId, data: { item } });
      }
    }
  }
  visit(graph.children ?? []);
  return nodes;
}

function Diagram({ response, actions, initialNodes, initialEdges }: {
  response: MapResponse; actions: Actions; initialNodes: DiagramNode[]; initialEdges: DiagramEdge[];
}) {
  const [nodes, , onNodesChange] = useNodesState<DiagramNode>(initialNodes);
  const [edges, , onEdgesChange] = useEdgesState<DiagramEdge>(initialEdges);
  if (!response.items.length && !response.groups.length) return <p className="map-empty">No components declared yet</p>;
  return <div className="flow-stage" onKeyDownCapture={(event) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    if (!(event.target instanceof Element)) return;
    const id = event.target.closest<HTMLElement>(".react-flow__node")?.dataset.id;
    const node = nodes.find((item) => item.id === id);
    if (node?.type !== "component") return;
    event.preventDefault();
    event.stopPropagation();
    const selection = actions.select(node.data.item);
    void (event.key === "Enter" ? selection.then(() => actions.open(node.data.item)) : selection).catch(actions.showError);
  }}><ReactFlow nodes={nodes} edges={edges} onNodesChange={onNodesChange} onEdgesChange={onEdgesChange}
    nodeTypes={nodeTypes} nodesConnectable={false} deleteKeyCode={null} fitView
    onNodeDragStop={(_, node) => {
      const key = `${response.snapshot}:${response.parent}`;
      const saved = positions.get(key) ?? new Map();
      saved.set(node.id, node.position);
      positions.set(key, saved);
    }}
    onNodeClick={(_, node) => { if (node.type === "component") void actions.select(node.data.item).catch(actions.showError); }}
    onNodeDoubleClick={(_, node) => { if (node.type === "component") void actions.open(node.data.item).catch(actions.showError); }}
    onEdgeClick={(_, edge) => { if (edge.data) void actions.showEvidence(edge.data.relation).catch(actions.showError); }}>
    <Background /><Controls />
  </ReactFlow></div>;
}

let root: Root | undefined;
export function paintTargetFlow(host: HTMLElement, response: MapResponse, actions: Actions, kinds: readonly string[], layout: DiagramNode[]) {
  root?.unmount();
  const container = element("section", "", "target-flow");
  container.setAttribute("aria-label", "Architecture diagram");
  host.replaceChildren(container);
  root = createRoot(container);
  const ids = new Set(layout.filter((node) => node.type === "component").map((node) => node.id));
  const saved = positions.get(`${response.snapshot}:${response.parent}`);
  const nodes = layout.map((node) => ({ ...node, position: saved?.get(node.id) ?? node.position }));
  const edges: DiagramEdge[] = response.edges.flatMap((relation) =>
    relation.drawn && relation.target !== null && ids.has(relation.source) && ids.has(relation.target) && kinds.includes(relation.kind)
      ? [{ id: relation.id, source: relation.source, target: relation.target, label: relation.title ?? relation.kind,
        markerEnd: { type: MarkerType.Arrow }, style: { strokeDasharray: "6 4" }, data: { relation } }] : []);
  root.render(<Diagram response={response} actions={actions} initialNodes={nodes} initialEdges={edges} />);
  return new Set(edges.map((edge) => edge.id));
}
