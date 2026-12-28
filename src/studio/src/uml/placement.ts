import type { ElkNode, ElkPoint } from "elkjs";

export type Route = ElkPoint[][];
export type PlacedNode = { id: string; position: ElkPoint; width: number; height: number; parentId?: string };
export type Placement = ReturnType<typeof readLayout>;

// A diagram with more lines than this is dense, in Design and in Explore.
const denseRelationLimit = 32;

export function isDenseRelationCount(count: number): boolean {
  return count > denseRelationLimit;
}

export function readLayout(graph: ElkNode) {
  const nodes: PlacedNode[] = [];
  const offsets = new Map<string, ElkPoint>();
  const edges: { edge: NonNullable<ElkNode["edges"]>[number]; owner: string }[] = [];
  function visit(entry: ElkNode, parent: ElkPoint, parentId?: string) {
    const position = { x: entry.x ?? 0, y: entry.y ?? 0 };
    const offset = { x: parent.x + position.x, y: parent.y + position.y };
    offsets.set(entry.id, offset);
    if (entry !== graph) {
      nodes.push({ id: entry.id, position, width: entry.width ?? 0, height: entry.height ?? 0, parentId });
    }
    for (const edge of entry.edges ?? []) edges.push({ edge, owner: entry.id });
    for (const child of entry.children ?? []) visit(child, offset, entry === graph ? undefined : entry.id);
  }
  visit(graph, { x: 0, y: 0 });
  const routes = new Map<string, Route>();
  for (const { edge, owner } of edges) {
    const offset = offsets.get(edge.container ?? owner);
    if (!offset) continue;
    const route = (edge.sections ?? []).map((section) =>
      [section.startPoint, ...(section.bendPoints ?? []), section.endPoint]
        .map(({ x, y }) => ({ x: x + offset.x, y: y + offset.y })));
    if (route.length) routes.set(edge.id, route);
  }
  return { nodes, routes };
}
