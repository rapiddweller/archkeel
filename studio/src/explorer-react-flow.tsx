import { useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  Background, Controls, Handle, MarkerType, Position, ReactFlow,
  useEdgesState, useNodesState, type Edge, type Node, type NodeProps,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import "./explorer-react-flow.css";
import type { DeclaredEntity, DeclaredUml, MapEdge, MapResponse, StudioItem } from "./studio-model.js";
import { WorkspaceRoot, type WorkspaceProps } from "./explorer-workspace.js";

type ComponentNode = Node<{ item: StudioItem }, "component">;
type GroupNode = Node<{ label: string }, "group">;
export type DiagramNode = ComponentNode | GroupNode;
type DiagramEdge = Edge<{ relation: MapEdge }>;
type TargetRelation = MapEdge & { target: string };
export interface FlowActions {
  open(item: StudioItem): Promise<void>;
  select(item: StudioItem): Promise<void>;
  showEvidence(edge: MapEdge): Promise<void>;
  showError(error: unknown): void;
}

export function mountTargetWorkspace(host: HTMLElement, props: WorkspaceProps) {
  createRoot(host).render(<WorkspaceRoot {...props} />);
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

export function visibleTargetRelations(
  response: MapResponse, nodes: DiagramNode[], kinds: readonly string[],
): TargetRelation[] {
  const ids = new Set(nodes.filter((node) => node.type === "component").map((node) => node.id));
  return response.edges.filter((relation): relation is TargetRelation =>
    relation.drawn && relation.target !== null && ids.has(relation.source)
      && ids.has(relation.target) && kinds.includes(relation.kind));
}

function Diagram({ response, actions, initialNodes, initialEdges, selected }: {
  response: MapResponse; actions: FlowActions; initialNodes: DiagramNode[]; initialEdges: DiagramEdge[];
  selected: string | null;
}) {
  const [nodes, setNodes, onNodesChange] = useNodesState<DiagramNode>(initialNodes.map((node) => ({
    ...node, selected: node.type === "component" && node.id === selected,
  })));
  const [edges, , onEdgesChange] = useEdgesState<DiagramEdge>(initialEdges);
  useEffect(() => {
    setNodes((current) => current.map((node) => ({
      ...node, selected: node.type === "component" && node.id === selected,
    })));
  }, [selected, setNodes]);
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

type UmlNode = Node<{ entity: DeclaredEntity; members: DeclaredEntity[] }, "uml">;

function UmlCard({ data }: NodeProps<UmlNode>) {
  const { entity, members } = data;
  return <div className="flow-component flow-uml">
    <Handle type="target" position={Position.Left} />
    <div>«{entity.kind}» · declared</div>
    <strong>{entity.qualified_name}</strong>
    <div className="flow-name">Visibility: {entity.visibility?.kind ?? "not declared"}</div>
    {entity.kind === "type_alias" && <div className="flow-name">Type: {entity.annotation === null ? "null" : entity.annotation ?? "not declared"}</div>}
    <div className="flow-name">Owner: {entity.parent_id ?? "not declared"}</div>
    <div className="flow-name">Provenance: {entity.provenance?.join(", ") || "not declared"}</div>
    {members.map((member) => <div key={member.id} className="flow-name">
      {member.visibility?.kind ?? "visibility not declared"} {member.qualified_name}
      {member.kind === "method" && (member.signature
        ? `(${member.signature.parameters?.map((p) => `${p.name}: ${p.annotation === null ? "null" : p.annotation ?? "type not declared"} [kind: ${p.kind ?? "not declared"}; default: ${p.default === undefined ? "not declared" : p.default === null ? "null" : p.default}; default known: ${p.default_known ?? "not declared"}]`).join(", ") ?? "parameters not declared"}) → ${member.signature.returns === null ? "return: null" : member.signature.returns ?? "return not declared"}`
        : member.signature === null ? " · signature: null" : " · signature not declared")}
      {member.kind === "attribute" && `: ${member.annotation === null ? "null" : member.annotation ?? "type not declared"}`}
      <div>Provenance: {member.provenance?.join(", ") || "not declared"}</div>
      <details><summary>Member declaration</summary><pre>{JSON.stringify(member, null, 2)}</pre></details>
    </div>)}
    <div className="flow-names-label">Errors, constraints and multiplicity: not available</div>
    <Handle type="source" position={Position.Right} />
  </div>;
}

const umlNodeTypes = { uml: UmlCard };

function UmlDiagram({ uml, view }: { uml: DeclaredUml; view: "interfaces" | "classes" }) {
  const [nodes, setNodes, onNodesChange] = useNodesState<UmlNode>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  const [error, setError] = useState("");
  const { entities, relations, omitted, omittedEntities } = useMemo(() => {
    const declaredEntities = uml.entities ?? [];
    const declaredRelations = uml.relationships ?? [];
    const kinds = view === "interfaces" ? ["interface"] : ["class", "enum", "type_alias"];
    const selected = new Set(declaredEntities.filter((item) => kinds.includes(item.kind)).map((item) => item.id));
    const related = new Set(view === "interfaces" ? declaredRelations.flatMap((item) =>
      item.kind === "realizes" && item.target_id && selected.has(item.target_id)
        ? [item.source_id] : []) : []);
    const entities = declaredEntities.filter((item) => selected.has(item.id) ||
      (related.has(item.id) && ["class", "enum"].includes(item.kind)));
    const ids = new Set(entities.map((item) => item.id));
    const interfaces = new Set(entities.filter((item) => item.kind === "interface").map((item) => item.id));
    const implementers = new Set(entities.filter((item) => item.kind === "class" || item.kind === "enum").map((item) => item.id));
    const relations = declaredRelations.filter((item) => item.kind === "realizes" &&
      implementers.has(item.source_id) && item.target_id != null && interfaces.has(item.target_id));
    return {
      entities, relations,
      omitted: declaredRelations.filter((item) => !relations.includes(item)),
      omittedEntities: declaredEntities.filter((item) =>
        !ids.has(item.id) && !(item.parent_id && ids.has(item.parent_id))),
    };
  }, [uml, view]);
  useEffect(() => {
    let active = true;
    setError("");
    const members = (item: DeclaredEntity) => (uml.entities ?? []).filter((member) => member.parent_id === item.id);
    window.ArchkeelReportPlacement.layout({
      id: "declared-uml",
      layoutOptions: { "elk.algorithm": "layered", "elk.direction": "RIGHT",
        "elk.layered.spacing.nodeNodeBetweenLayers": "120" },
      children: entities.map((item) => ({ id: item.id, width: 300, height: 190 + 38 * members(item).length })),
      edges: relations.flatMap((item) => item.target_id
        ? [{ id: item.id, sources: [item.source_id], targets: [item.target_id] }] : []),
    }).then((graph) => {
      if (!active) return;
      setNodes(entities.map((entity) => {
        const placed = graph.children?.find((item) => item.id === entity.id);
        return { id: entity.id, type: "uml", position: { x: placed?.x ?? 0, y: placed?.y ?? 0 },
          data: { entity, members: members(entity) } };
      }));
      setEdges(relations.flatMap((item) => item.target_id
        ? [{ id: item.id, source: item.source_id, target: item.target_id, label: item.kind,
          markerEnd: "uml-realization", style: { strokeDasharray: "6 4" } }] : []));
    }).catch(() => { if (active) setError("The declared UML layout failed."); });
    return () => { active = false; };
  }, [uml, entities, relations, setNodes, setEdges]);
  const undrawnEntities = error ? uml.entities ?? [] : omittedEntities;
  const undrawnRelations = error ? uml.relationships ?? [] : omitted;
  return <div className="flow-stage">
    {error && <p role="alert">{error}</p>}
    <svg width="0" height="0" aria-hidden="true"><defs>
      <marker id="uml-realization" viewBox="0 0 12 12" refX="12" refY="6"
        markerWidth="12" markerHeight="12" orient="auto" markerUnits="strokeWidth">
        <path d="M 0 0 L 12 6 L 0 12 Z" fill="var(--surface-0, #0f1014)"
          stroke="var(--line-strong, #7b7c83)" />
      </marker>
    </defs></svg>
    {!uml.entities ? <p>UML entities not declared</p> : !error && !nodes.length && <p>No declared {view} available</p>}
    <details className="flow-omitted">
      <summary>{uml.relationships ? `${undrawnRelations.length} declared relationships not drawn` : "UML relationships not declared"}
        {" · "}{uml.entities ? `${undrawnEntities.length} declared entities not drawn` : "UML entities not declared"}</summary>
      <ul>{undrawnEntities.map((item) => <li key={item.id}>
        {item.qualified_name} · {item.kind} · not drawn <pre>{JSON.stringify(item, null, 2)}</pre>
      </li>)}</ul>
      <ul>{undrawnRelations.map((item) => <li key={item.id}>
        {item.source_id} → {item.target_id ?? "not declared"} · {item.kind}
        <pre>{JSON.stringify(item, null, 2)}</pre>
      </li>)}</ul>
    </details>
    {!error && <ReactFlow nodes={nodes} edges={edges} onNodesChange={onNodesChange} onEdgesChange={onEdgesChange}
      nodeTypes={umlNodeTypes} nodesConnectable={false} deleteKeyCode={null} fitView>
      <Background /><Controls />
    </ReactFlow>}
  </div>;
}

function TargetViews({ response, actions, nodes, edges, selected }: {
  response: MapResponse; actions: FlowActions; nodes: DiagramNode[]; edges: DiagramEdge[];
  selected: string | null;
}) {
  const [view, setView] = useState<"components" | "interfaces" | "classes">("components");
  return <>
    {response.declared_uml ? <nav aria-label="Declared UML views">
      <span>Declared UML · whole contract </span>
      {(["components", "interfaces", "classes"] as const).map((name) =>
        <button key={name} type="button" aria-pressed={view === name} onClick={() => setView(name)}>{name}</button>)}
    </nav> : <p>{response.declared_uml === null ? "UML not declared" : "UML declaration not available"}</p>}
    {view === "components" || !response.declared_uml
      ? <Diagram response={response} actions={actions} initialNodes={nodes} initialEdges={edges} selected={selected} />
      : <UmlDiagram uml={response.declared_uml} view={view} />}
  </>;
}

export function TargetFlow({ response, actions, kinds, nodes, selected }: {
  response: MapResponse;
  actions: FlowActions;
  kinds: readonly string[];
  nodes: DiagramNode[];
  selected: string | null;
}) {
  const edges: DiagramEdge[] = visibleTargetRelations(response, nodes, kinds).map((relation) =>
    ({ id: relation.id, source: relation.source, target: relation.target, label: relation.title ?? relation.kind,
      markerEnd: { type: MarkerType.Arrow }, style: { strokeDasharray: "6 4" }, data: { relation } }));
  const saved = positions.get(`${response.snapshot}:${response.parent}`);
  const positioned = nodes.map((node) => ({ ...node, position: saved?.get(node.id) ?? node.position }));
  return <TargetViews response={response} actions={actions} nodes={positioned} edges={edges} selected={selected} />;
}
