import type { MapEdge, MapResponse, StudioEdge } from "./studio-model.js";

export type LayoutMode = "groups" | "down" | "right";
export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type Bounds = { left: number; right: number; top: number; bottom: number };
export type RoutedEdge = MapEdge & { target: string };
export type LayoutNode = Size & {
  id: string;
  children?: LayoutNode[];
  ports?: (Size & Point & { id: string; layoutOptions: Record<string, string> })[];
  layoutOptions?: Record<string, string>;
};
export type LayoutGraph = {
  id: string;
  children: LayoutNode[];
  edges: { id: string; sources: string[]; targets: string[]; labels: (Size & { id: string; text: string })[] }[];
  layoutOptions: Record<string, string>;
};
export type ExpectedLayout = { nodeIds: string[]; frameIds: string[]; edgeIds: string[]; labelIds: string[] };
export interface ArchitecturePort {
  id: string;
  node: string;
  label: string;
  identity?: string;
  side: "WEST" | "EAST";
  kind: "public" | "interface";
}

export const mapCardWidth = 224;
const publicPortId = (node: string, name: string) => JSON.stringify(["public", node, name]);
const interfacePortId = (edge: string, side: ArchitecturePort["side"]) => JSON.stringify(["interface", edge, side]);

export function architecturePorts(response: MapResponse) {
  const ports: ArchitecturePort[] = [];
  const parts = new Set(response.items.filter((item) => item.kind === "part").map((item) => item.id));
  for (const item of [...response.items, ...response.stubs]) {
    if (item.kind !== "component") continue;
    for (const name of item.public_names ?? []) {
      ports.push({ node: item.id, label: name.display_name, identity: name.identity, id: publicPortId(item.id, name.identity), side: "WEST", kind: "public" });
    }
  }
  for (const edge of response.edges) {
    if (edge.kind !== "interface" || edge.target === null || !parts.has(edge.source) || !parts.has(edge.target)) continue;
    const label = edge.title ?? edge.id;
    ports.push(
      { node: edge.source, label, id: interfacePortId(edge.id, "EAST"), side: "EAST", kind: "interface" },
      { node: edge.target, label, id: interfacePortId(edge.id, "WEST"), side: "WEST", kind: "interface" },
    );
  }
  return ports;
}

export function buildArchitectureGraph(
  response: MapResponse, heights: ReadonlyMap<string, number>, ports: readonly ArchitecturePort[],
  offsets: ReadonlyMap<string, number>, mode: LayoutMode, edgeName: (edge: StudioEdge) => string,
) {
  const { parent, groups, edges, items } = response;
  const parts = new Set(items.filter((item) => item.kind === "part").map((item) => item.id));
  const containers = new Set([...groups, ...items.filter((item) =>
    item.kind === "layer" || item.kind === "directory" || item.kind === "file_group")].map((item) => item.id));
  const frameIds = new Set(groups.map((group) => group.id));
  const drawn = edges.filter((edge): edge is RoutedEdge => edge.drawn && edge.target !== null
    && !containers.has(edge.source) && !containers.has(edge.target)
    && ((!parts.has(edge.source) && !parts.has(edge.target))
      || (edge.kind === "interface" && parts.has(edge.source) && parts.has(edge.target))));
  const graphEdges = drawn.filter((edge) => edge.scope_class === "internal");
  const ranked = groups.some((group) => group.layer_rank !== undefined);
  const compact = !ranked && !graphEdges.length && !groups.length;
  const graphRoot = "map-root";
  const children = new Map<string, LayoutNode[]>();
  const options = {
    "elk.algorithm": compact ? "rectpacking" : "layered",
    "elk.direction": ranked ? "UP" : mode === "down" || mode === "groups" && items.length > 4 && graphEdges.length > 8 ? "DOWN" : "RIGHT",
    "elk.hierarchyHandling": "INCLUDE_CHILDREN", "elk.edgeRouting": "ORTHOGONAL",
    "elk.padding": "[top=42,left=28,bottom=22,right=28]",
    "elk.separateConnectedComponents": String(!ranked), "elk.spacing.nodeNode": ranked ? "22" : "32",
    "elk.layered.spacing.nodeNodeBetweenLayers": ranked ? "12" : "58",
    "elk.rectpacking.widthApproximation.targetWidth": "936",
    "elk.aspectRatio": "1.5",
    ...(ranked ? { "elk.partitioning.activate": "true" }
      : graphEdges.length > 8 && !groups.length ? { "elk.layered.wrapping.strategy": "MULTI_EDGE" } : {}),
  };
  const nodeId = (id: string) => "node:" + id;
  const groupChildren = (id: string) => {
    const existing = children.get(id);
    if (existing) return existing;
    const nodes: LayoutNode[] = [];
    children.set(id, nodes);
    return nodes;
  };
  const append = (owner: string | null | undefined, node: LayoutNode) => {
    groupChildren(owner && owner !== parent && frameIds.has(owner) ? nodeId(owner) : graphRoot).push(node);
  };
  for (const group of groups) {
    append(group.parent, {
      id: nodeId(group.id), children: groupChildren(nodeId(group.id)), width: mapCardWidth, height: 64,
      layoutOptions: {
        "elk.padding": "[top=39,left=18,bottom=13,right=18]",
        ...(group.layer_rank === undefined ? {} : { "elk.partitioning.partition": String(group.layer_rank) }),
      },
    });
  }
  const portIds = new Set(ports.map((port) => port.id));
  for (const item of items) {
    const anchors = ports.filter((port) => port.node === item.id).map((port) => ({
      id: port.id, width: 0, height: 0, x: port.side === "WEST" ? 0 : mapCardWidth,
      y: offsets.get(port.id) ?? 24, layoutOptions: { "elk.port.side": port.side },
    }));
    append(item.parent, {
      id: nodeId(item.id), width: mapCardWidth, height: heights.get(item.id) ?? 0,
      ...(anchors.length ? { ports: anchors, layoutOptions: { "elk.portConstraints": "FIXED_POS" } } : {}),
    });
  }
  const boundTargets = new Map<string, string[]>();
  for (const edge of drawn) {
    if (edge.kind !== "requires") continue;
    const targets = [...new Set(edge.through ?? [])].map((name) => publicPortId(edge.target, name));
    const bound = targets.filter((id) => portIds.has(id));
    if (bound.length) boundTargets.set(edge.id, bound);
  }
  const portRoutes = new Map<string, string[]>();
  const named = graphEdges.flatMap((edge) => {
    const source = interfacePortId(edge.id, "EAST");
    const target = interfacePortId(edge.id, "WEST");
    if (portIds.has(source) && portIds.has(target)) {
      portRoutes.set(edge.id, [edge.id]);
      return [{ id: edge.id, sources: [source], targets: [target], labels: [] }];
    }
    const routes = (boundTargets.get(edge.id) ?? []).map((id) => ({
      id: JSON.stringify([edge.id, id]), sources: [nodeId(edge.source)], targets: [id], labels: [],
    }));
    if (routes.length) portRoutes.set(edge.id, routes.map((route) => route.id));
    return routes;
  });
  const represented = placementEdges(graphEdges.filter((edge) => !portRoutes.has(edge.id)), ranked ? 12 : 24)
    .map((edge) => {
      const text = edgeName(edge);
      return { id: edge.id, sources: [nodeId(edge.source)], targets: [nodeId(edge.target)],
        labels: graphEdges.length > 8 || groups.length ? [] : [{ id: "label:" + edge.id, text, width: Math.min(225, text.length * 7 + 16), height: 26 }] };
    });
  const layoutEdges = [...named, ...represented];
  return {
    graph: { id: graphRoot, children: children.get(graphRoot) ?? [], edges: layoutEdges, layoutOptions: options },
    expected: {
      nodeIds: items.map((item) => nodeId(item.id)), frameIds: groups.map((group) => nodeId(group.id)),
      edgeIds: layoutEdges.map(({ id }) => id), labelIds: layoutEdges.flatMap((edge) => edge.labels.map(({ id }) => id)),
    },
    edges: drawn,
    portRoutes,
    boundTargets,
  };
}

function placementEdges(edges: RoutedEdge[], limit: number) {
  if (edges.length <= limit) return edges;
  const degree = new Map<string, number>();
  return [...edges].sort((a, b) => Number(b.origin === "declared") - Number(a.origin === "declared")
      || (b.count ?? 1) - (a.count ?? 1) || a.id.localeCompare(b.id))
    .filter((edge) => {
      const count = degree.get(edge.source) ?? 0;
      if (count === 2) return false;
      degree.set(edge.source, count + 1);
      return true;
    }).slice(0, limit);
}
