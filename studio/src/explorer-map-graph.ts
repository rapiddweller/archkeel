import type { MapEdge, MapResponse } from "./studio-model.js";

export type Bounds = { left: number; right: number; top: number; bottom: number };
export type RoutedEdge = MapEdge & { target: string };
export interface ArchitecturePort {
  id: string;
  node: string;
  label: string;
  identity?: string;
  side: "WEST" | "EAST";
  kind: "public" | "interface";
}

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
