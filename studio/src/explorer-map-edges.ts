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

const round = (value: number) => Math.round(value * 100) / 100;
const range = (low: number, high: number, shift: number) =>
  Math.min(Math.max((low + high) / 2 + shift, low + 4), high - 4);

// Orthogonal route that starts and ends exactly on a box border. It is a pure function of the boxes.
function route(from: Bounds, to: Bounds, shift: number, boxes: readonly Bounds[]): Point[] {
  const sharedX = [Math.max(from.left, to.left), Math.min(from.right, to.right)];
  const sharedY = [Math.max(from.top, to.top), Math.min(from.bottom, to.bottom)];
  if (sharedX[1] - sharedX[0] > 12 && (from.bottom <= to.top || to.bottom <= from.top)) {
    const x = range(sharedX[0], sharedX[1], shift);
    const down = from.bottom <= to.top;
    return [{ x, y: down ? from.bottom : from.top }, { x, y: down ? to.top : to.bottom }];
  }
  if (sharedY[1] - sharedY[0] > 12 && (from.right <= to.left || to.right <= from.left)) {
    const y = range(sharedY[0], sharedY[1], shift);
    const right = from.right <= to.left;
    const [x1, x2] = right ? [from.right, to.left] : [from.left, to.right];
    const blocked = boxes.some((box) => box !== from && box !== to && box.top < y && box.bottom > y
      && box.left < Math.max(x1, x2) && box.right > Math.min(x1, x2));
    if (!blocked) return [{ x: x1, y }, { x: x2, y }];
  }
  const x1 = range(from.left, from.right, shift);
  const x2 = range(to.left, to.right, shift);
  const y = Math.min(from.top, to.top) - 10 - Math.abs(shift);
  return [{ x: x1, y: from.top }, { x: x1, y }, { x: x2, y }, { x: x2, y: to.top }];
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
  const boxes = [...new Set(routed.flatMap(({ from, to }) => [from, to]))];
  for (const item of routed) {
    const { edge, from, to } = item;
    const way = route(from, to, offsets.get(item) ?? 0, boxes);
    const tip = way[way.length - 1];
    const before = way[way.length - 2];
    const run = Math.hypot(tip.x - before.x, tip.y - before.y) || 1;
    const ux = (tip.x - before.x) / run;
    const uy = (tip.y - before.y) / run;
    const base = { x: round(tip.x - ux * headLength), y: round(tip.y - uy * headLength) };
    const wing = (side: number) => `${round(base.x - uy * headHalfWidth * side)} ${round(base.y + ux * headHalfWidth * side)}`;
    const path = (points: Point[]) => points.map(({ x, y }, index) => `${index ? "L" : "M"} ${round(x)} ${round(y)}`).join(" ");
    const group = svgElement("g", {
      class: `map-edge origin-${edge.origin} kind-${edge.kind}`,
      "data-edge": edge.id, "data-from": edge.source, "data-to": edge.target,
    }, svg);
    svgElement("path", { class: "map-edge-line", d: path([...way.slice(0, -1), base]) }, group);
    svgElement("path", { class: "map-edge-head", d: `M ${round(tip.x)} ${round(tip.y)} L ${wing(1)} L ${wing(-1)} Z` }, group);
    const name = mapEdgeName(edge);
    const hit = svgElement("path", {
      class: "map-edge-hit", d: path(way), tabindex: 0, role: "button", "aria-label": name,
    }, group);
    svgElement("title", {}, hit).textContent = name;
    hit.addEventListener("click", () => open(edge));
    hit.addEventListener("keydown", (event) => {
      if (event.key === "Enter") open(edge);
    });
  }
}
