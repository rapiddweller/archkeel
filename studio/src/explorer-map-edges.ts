import { svgElement } from "./studio-dom.js";
import type { Bounds, RoutedEdge } from "./explorer-map-graph.js";
import type { MapResponse } from "./studio-model.js";
import { known } from "./studio-state.js";
import { facets, mapEdgeName, type FacetId } from "./explorer-map-view.js";

type Point = { x: number; y: number };
type Anchors = {
  boxes: ReadonlyMap<string, Bounds>; frames: ReadonlyMap<string, Bounds>; folded: ReadonlySet<string>;
  scope: Bounds;
};
export type Routed = { edge: RoutedEdge; from: Bounds; to: Bounds };
export interface EdgeCounts {
  drawn: number;
  inside: number;
  notDrawn: number;
  otherFacet: number;
  outside: number;
  untargeted: number;
}

const headLength = 9;
const headHalfWidth = 4.5;
const lane = 6;
export const denseLimit = 24;

// A relation ends on the nearest visible box: its own tile, the folded band that holds it, or the
// title strip of the open scope when it names the scope itself.
function anchor(id: string | null, parent: string, { boxes, frames, folded, scope }: Anchors): Bounds | undefined {
  if (id === parent) return scope;
  let current = id;
  for (let depth = 0; current && depth < 32; depth++) {
    const box = boxes.get(current) ?? (folded.has(current) ? frames.get(current) : undefined);
    if (box) return box;
    current = known.get(current)?.parent ?? null;
  }
  return undefined;
}

const middle = (box: Bounds): Point => ({ x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2 });
const round = (value: number) => Math.round(value * 100) / 100;

// The point where the ray from the box centre toward `target` leaves the box.
function border(box: Bounds, centre: Point, target: Point): Point {
  const dx = target.x - centre.x;
  const dy = target.y - centre.y;
  const reach = Math.min(dx ? (box.right - box.left) / 2 / Math.abs(dx) : Infinity,
    dy ? (box.bottom - box.top) / 2 / Math.abs(dy) : Infinity);
  return { x: round(centre.x + dx * reach), y: round(centre.y + dy * reach) };
}

export function routeEdges(response: MapResponse, anchors: Anchors, facet: FacetId) {
  const kinds = facets.find((item) => item.id === facet)?.kinds ?? [];
  const counts: EdgeCounts = { drawn: 0, inside: 0, notDrawn: 0, otherFacet: 0, outside: 0, untargeted: 0 };
  const routed: Routed[] = [];
  for (const edge of response.edges) {
    const from = anchor(edge.source, response.parent, anchors);
    const to = anchor(edge.target, response.parent, anchors);
    const touchesScope = edge.source === response.parent || edge.target === response.parent;
    if (edge.scope_class === "untargeted" || edge.target === null) counts.untargeted++;
    else if (edge.scope_class !== "internal") counts.outside++;
    else if (!kinds.includes(edge.kind)) counts.otherFacet++;
    else if (!edge.drawn && !touchesScope) counts.notDrawn++;
    else if (!from || !to || from === to) counts.inside++;
    else {
      routed.push({ edge: { ...edge, target: edge.target }, from, to });
      counts.drawn++;
    }
  }
  return { routed, counts };
}

export function describeCounts(label: string, counts: EdgeCounts, incomplete: boolean) {
  const parts = [counts.drawn ? `${counts.drawn} drawn${counts.drawn > denseLimit ? " (faint: select an element)" : ""}` : "none drawn"];
  if (counts.inside) parts.push(`${counts.inside} inside one element`);
  if (counts.notDrawn) parts.push(`${counts.notDrawn} not drawn (limit)`);
  if (counts.otherFacet) parts.push(`${counts.otherFacet} in other facets`);
  if (counts.outside) parts.push(`${counts.outside} outside scope`);
  if (counts.untargeted) parts.push(`${counts.untargeted} with no linked target`);
  if (incomplete) parts.push("coverage incomplete");
  return `${label} · ${parts.join(" · ")}`;
}

// Parallel and opposite relations between two boxes keep separate lanes.
function lanes(routed: readonly Routed[]) {
  const groups = new Map<string, Routed[]>();
  for (const item of routed) {
    const key = [item.edge.source, item.edge.target].sort().join("\n");
    groups.set(key, [...(groups.get(key) ?? []), item]);
  }
  const offsets = new Map<Routed, number>();
  for (const group of groups.values()) {
    group.sort((a, b) => a.edge.source.localeCompare(b.edge.source) || a.edge.kind.localeCompare(b.edge.kind)
      || a.edge.id.localeCompare(b.edge.id));
    group.forEach((item, index) => offsets.set(item, (index - (group.length - 1) / 2) * lane));
  }
  return offsets;
}

export function paintEdges(
  plane: HTMLElement, routed: readonly Routed[], width: number, height: number, open: (edge: RoutedEdge) => void,
) {
  const svg = svgElement("svg", { class: "map-edges" + (routed.length > denseLimit ? " dense" : ""), width, height, viewBox: `0 0 ${width} ${height}` }, plane);
  const offsets = lanes(routed);
  for (const item of routed) {
    const { edge, from, to } = item;
    const first = edge.source < edge.target;
    const a = middle(first ? from : to);
    const b = middle(first ? to : from);
    const length = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    const shift = offsets.get(item) ?? 0;
    const dx = (-(b.y - a.y) / length) * shift;
    const dy = ((b.x - a.x) / length) * shift;
    const start = middle(from);
    const end = middle(to);
    const source = { x: start.x + dx, y: start.y + dy };
    const target = { x: end.x + dx, y: end.y + dy };
    const out = border(from, source, target);
    const tip = border(to, target, source);
    const run = Math.hypot(tip.x - out.x, tip.y - out.y) || 1;
    const ux = (tip.x - out.x) / run;
    const uy = (tip.y - out.y) / run;
    const base = { x: round(tip.x - ux * headLength), y: round(tip.y - uy * headLength) };
    const wing = (side: number) => `${round(base.x - uy * headHalfWidth * side)} ${round(base.y + ux * headHalfWidth * side)}`;
    const group = svgElement("g", {
      class: `map-edge origin-${edge.origin} kind-${edge.kind}`,
      "data-edge": edge.id, "data-from": edge.source, "data-to": edge.target,
    }, svg);
    svgElement("path", { class: "map-edge-line", d: `M ${out.x} ${out.y} L ${base.x} ${base.y}` }, group);
    svgElement("path", { class: "map-edge-head", d: `M ${tip.x} ${tip.y} L ${wing(1)} L ${wing(-1)} Z` }, group);
    const name = mapEdgeName(edge);
    const hit = svgElement("path", {
      class: "map-edge-hit", d: `M ${out.x} ${out.y} L ${tip.x} ${tip.y}`,
      tabindex: 0, role: "button", "aria-label": name,
    }, group);
    svgElement("title", {}, hit).textContent = name;
    hit.addEventListener("click", () => open(edge));
    hit.addEventListener("keydown", (event) => {
      if (event.key === "Enter") open(edge);
    });
  }
}
