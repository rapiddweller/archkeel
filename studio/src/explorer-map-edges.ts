import { svgElement } from "./studio-dom.js";
import type { Bounds, RoutedEdge } from "./explorer-map-graph.js";
import type { MapResponse } from "./studio-model.js";
import { known } from "./studio-state.js";
import { facets, mapEdgeName, type FacetId } from "./explorer-map-view.js";

type Point = { x: number; y: number };
type Anchors = { boxes: ReadonlyMap<string, Bounds>; frames: ReadonlyMap<string, Bounds>; folded: ReadonlySet<string> };
export type Routed = { edge: RoutedEdge; edges: RoutedEdge[]; from: Bounds; to: Bounds };
export const edgeRelations = new WeakMap<SVGElement, readonly RoutedEdge[]>();
export interface EdgeCounts {
  drawn: number;
  inside: number;
  atScope: number;
  notDrawn: number;
  otherFacet: number;
  outside: number;
  untargeted: number;
  shared: number;
}

const headLength = 9;
const headHalfWidth = 4.5;
const lane = 6;
export const denseLimit = 24;

// A relation ends on the nearest visible box: its own tile or the folded band that holds it.
function anchor(id: string | null, { boxes, frames, folded }: Anchors): Bounds | undefined {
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

// A tile border point away from the public-port badge at the bottom right.
const bottomX = (box: Bounds, shift: number) =>
  Math.min(Math.max(box.left + 34 + shift, box.left + 6), box.right - 6);

// Orthogonal route that starts and ends exactly on a box border. It is a pure function of the
// boxes. A neighbour gets a straight line. Any other pair runs below the tiles and, across rows,
// along a lane in the padding of the scope, so it never crosses a tile or a band title.
function route(from: Bounds, to: Bounds, shift: number, boxes: readonly Bounds[], width: number, bus: number): Point[] {
  const sharedX = [Math.max(from.left, to.left), Math.min(from.right, to.right)];
  const sharedY = [Math.max(from.top, to.top), Math.min(from.bottom, to.bottom)];
  const below = to.top - from.bottom;
  const above = from.top - to.bottom;
  if (sharedX[1] - sharedX[0] > 12 && ((below >= 0 && below <= 24) || (above >= 0 && above <= 24))) {
    const x = range(sharedX[0], sharedX[1], shift);
    return below >= 0 ? [{ x, y: from.bottom }, { x, y: to.top }] : [{ x, y: from.top }, { x, y: to.bottom }];
  }
  if (sharedY[1] - sharedY[0] > 12 && (from.right <= to.left || to.right <= from.left)) {
    const y = range(sharedY[0], sharedY[1], shift);
    const right = from.right <= to.left;
    const [x1, x2] = right ? [from.right, to.left] : [from.left, to.right];
    const blocked = boxes.some((box) => box !== from && box !== to && box.top < y && box.bottom > y
      && box.left < Math.max(x1, x2) && box.right > Math.min(x1, x2));
    if (!blocked) return [{ x: x1, y }, { x: x2, y }];
  }
  const x1 = bottomX(from, shift);
  const x2 = bottomX(to, shift);
  const y1 = from.bottom + 12 + Math.abs(shift);
  if (Math.abs(from.bottom - to.bottom) < 4) {
    return [{ x: x1, y: from.bottom }, { x: x1, y: y1 }, { x: x2, y: y1 }, { x: x2, y: to.bottom }];
  }
  const folded = to.bottom - to.top < 40;
  // A tile with no tile at its left is entered from the left lane, so the arrowhead points at it.
  const firstInRow = !boxes.some((box) => box !== to && box.right <= to.left
    && box.top < to.bottom && box.bottom > to.top);
  if (!folded && firstInRow && to.left > 20) {
    const yt = (to.top + to.bottom) / 2 + shift;
    return [{ x: x1, y: from.bottom }, { x: x1, y: y1 }, { x: 6 + bus * 3, y: y1 }, { x: 6 + bus * 3, y: yt },
      { x: to.left, y: yt }];
  }
  // A folded band is entered from the side that faces the source, so the arrowhead points at it.
  const fromTop = folded && to.top > from.bottom;
  const y2 = fromTop ? to.top - 5 - Math.abs(shift) : to.bottom + 12 + Math.abs(shift);
  const laneX = (x1 + x2) / 2 < width / 2 ? 6 + bus * 3 : width - 6 - bus * 3;
  return [{ x: x1, y: from.bottom }, { x: x1, y: y1 }, { x: laneX, y: y1 }, { x: laneX, y: y2 },
    { x: x2, y: y2 }, { x: x2, y: fromTop ? to.top : to.bottom }];
}

export function routeEdges(response: MapResponse, anchors: Anchors, facet: FacetId) {
  const kinds = facets.find((item) => item.id === facet)?.kinds ?? [];
  const counts: EdgeCounts = { drawn: 0, inside: 0, atScope: 0, notDrawn: 0, otherFacet: 0, outside: 0, untargeted: 0, shared: 0 };
  const routed: Routed[] = [];
  const paths = new Map<string, Routed>();
  for (const edge of response.edges) {
    const from = anchor(edge.source, anchors);
    const to = anchor(edge.target, anchors);
    if (!kinds.includes(edge.kind)) counts.otherFacet++;
    else if (edge.scope_class === "untargeted" || edge.target === null) counts.untargeted++;
    else if (edge.scope_class !== "internal") counts.outside++;
    else if (!edge.drawn) {
      if (edge.source === response.parent || edge.target === response.parent) counts.atScope++;
      else counts.notDrawn++;
    }
    else if (!from || !to || from === to) counts.inside++;
    else {
      const selected = { ...edge, target: edge.target };
      const key = JSON.stringify([from, to, edge.kind]);
      const path = paths.get(key);
      if (path) {
        path.edges.push(selected);
        counts.shared++;
      } else {
        const path = { edge: selected, edges: [selected], from, to };
        paths.set(key, path);
        routed.push(path);
        counts.drawn++;
      }
    }
  }
  return { routed, counts };
}

export function describeCounts(label: string, counts: EdgeCounts, incomplete: boolean) {
  const parts = [counts.drawn ? `${counts.drawn} drawn${counts.drawn > denseLimit ? " (faint: select an element)" : ""}` : "none drawn"];
  if (counts.inside) parts.push(`${counts.inside} inside one element`);
  if (counts.shared) parts.push(`${counts.shared} share a line`);
  if (counts.atScope) parts.push(`${counts.atScope} to or from the open scope (not drawn)`);
  if (counts.notDrawn) parts.push(`${counts.notDrawn} not drawn (limit)`);
  if (counts.otherFacet) parts.push(`${counts.otherFacet} in other facets`);
  if (counts.outside) parts.push(`${counts.outside} outside scope (open the outside panel)`);
  if (counts.untargeted) parts.push(`${counts.untargeted} with no linked target`);
  if (incomplete) parts.push("coverage incomplete");
  return `${label} · ${parts.join(" · ")}`;
}

// Parallel and opposite relations between two boxes keep separate lanes.
function lanes(routed: readonly Routed[]) {
  const groups = new Map<string, Routed[]>();
  for (const item of routed) {
    const key = [JSON.stringify(item.from), JSON.stringify(item.to)].sort().join("\n");
    groups.set(key, [...(groups.get(key) ?? []), item]);
  }
  const offsets = new Map<Routed, number>();
  for (const group of groups.values()) {
    group.sort((a, b) => JSON.stringify(a.from).localeCompare(JSON.stringify(b.from)) || a.edge.kind.localeCompare(b.edge.kind)
      || a.edge.id.localeCompare(b.edge.id));
    group.forEach((item, index) => offsets.set(item, (index - (group.length - 1) / 2) * lane));
  }
  return offsets;
}

export function paintEdges(
  plane: HTMLElement, routed: readonly Routed[], width: number, height: number,
  boxes: readonly Bounds[], open: (edges: RoutedEdge[]) => void,
) {
  const svg = svgElement("svg", { class: "map-edges" + (routed.length > denseLimit ? " dense" : ""), width, height, viewBox: `0 0 ${width} ${height}` }, plane);
  const offsets = lanes(routed);
  for (const [index, item] of routed.entries()) {
    const { edge, from, to } = item;
    const way = route(from, to, offsets.get(item) ?? 0, boxes, width, index % 3);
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
    edgeRelations.set(group, item.edges);
    svgElement("path", { class: "map-edge-line", d: path([...way.slice(0, -1), base]) }, group);
    svgElement("path", { class: "map-edge-head", d: `M ${round(tip.x)} ${round(tip.y)} L ${wing(1)} L ${wing(-1)} Z` }, group);
    const name = mapEdgeName(edge) + (item.edges.length > 1 ? ` · ${item.edges.length} relations` : "");
    const hit = svgElement("path", {
      class: "map-edge-hit", d: path(way), tabindex: 0, role: "button", "aria-label": name,
    }, group);
    svgElement("title", {}, hit).textContent = name;
    hit.addEventListener("click", () => open(item.edges));
    hit.addEventListener("keydown", (event) => {
      if (event.key === "Enter") open(item.edges);
    });
  }
}
