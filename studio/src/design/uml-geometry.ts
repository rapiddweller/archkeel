import type { ElkPoint } from "elkjs";
import type { Route } from "../whiteboard/layout.js";

export type Rectangle = ElkPoint & { width: number; height: number };

export function edgeLabelSize(text: string) {
  const width = Array.from(text).reduce((size, char) => size + (char.charCodeAt(0) > 127 ? 12 : 7), 12);
  return { width, height: 20 };
}

export function rectanglesOverlap(a: Rectangle, b: Rectangle, gap = 0) {
  return a.x < b.x + b.width + gap && a.x + a.width + gap > b.x &&
    a.y < b.y + b.height + gap && a.y + a.height + gap > b.y;
}

function segments(route: Route) {
  return route.flatMap(section => section.slice(1).map((end, index) => {
    const start = section[index];
    return {
      start, end, horizontal: start.y === end.y,
      length: Math.abs(start.x - end.x) + Math.abs(start.y - end.y),
    };
  }).filter(({ length }) => length > 0));
}

export function routeHitsCard(route: Route, card: Rectangle) {
  return segments(route).some(({ start, end }) => rectanglesOverlap(card, {
    x: Math.min(start.x, end.x), y: Math.min(start.y, end.y),
    width: Math.abs(start.x - end.x), height: Math.abs(start.y - end.y),
  }));
}

export function placeEdgeLabel(text: string, route: Route, obstacles: readonly Rectangle[]) {
  if (!text) return undefined;
  const { width, height } = edgeLabelSize(text);
  const ordered = segments(route).sort((a, b) => b.length - a.length);
  for (const { start, end, horizontal, length } of ordered) {
    const [a, b] = horizontal ? [start.x, end.x] : [start.y, end.y];
    const across = horizontal ? start.y : start.x;
    const alongHalf = (horizontal ? width : height) / 2;
    const acrossHalf = (horizontal ? height : width) / 2;
    const midpoint = (a + b) / 2;
    const room = Math.max(0, length / 2 - alongHalf);
    // Test the nearest free center on this segment before trying a shorter segment.
    const blocked = obstacles.flatMap(box => {
      const [x, y, w, h] = horizontal ? [box.x, box.y, box.width, box.height] : [box.y, box.x, box.height, box.width];
      return across + acrossHalf + 3 > y && across - acrossHalf - 3 < y + h
        ? [{ low: x - alongHalf - 3, high: x + w + alongHalf + 3 }] : [];
    });
    const options = [midpoint, ...blocked.flatMap(({ low, high }) => [low, high])];
    const center = options.sort((x, y) => Math.abs(x - midpoint) - Math.abs(y - midpoint)).find(value =>
      Math.abs(value - midpoint) <= room && !blocked.some(({ low, high }) => value > low && value < high));
    if (center !== undefined) return {
      x: (horizontal ? center : across) - width / 2,
      y: (horizontal ? across : center) - height / 2, width, height,
    };
  }
  return undefined;
}

export function routesShareSegment(a: Route, b: Route) {
  const second = segments(b);
  return segments(a).some(first => second.some(segment => {
    if (first.horizontal !== segment.horizontal) return false;
    const horizontal = first.horizontal;
    if ((horizontal ? first.start.y : first.start.x) !== (horizontal ? segment.start.y : segment.start.x)) return false;
    const [a1, a2] = horizontal ? [first.start.x, first.end.x] : [first.start.y, first.end.y];
    const [b1, b2] = horizontal ? [segment.start.x, segment.end.x] : [segment.start.y, segment.end.y];
    return Math.max(Math.min(a1, a2), Math.min(b1, b2)) < Math.min(Math.max(a1, a2), Math.max(b1, b2));
  }));
}

function moveEnd(port: ElkPoint, next: ElkPoint, delta: ElkPoint) {
  if (delta.x === 0 && delta.y === 0) return [port];
  const moved = { x: port.x + delta.x, y: port.y + delta.y };
  const horizontal = port.y === next.y;
  const middle = horizontal ? (port.x + next.x) / 2 : (port.y + next.y) / 2;
  // Keep the side of the ELK port when a card moves.
  return horizontal ? [moved, { x: middle, y: moved.y }, { x: middle, y: next.y }]
    : [moved, { x: moved.x, y: middle }, { x: next.x, y: middle }];
}

export function shiftRoute(route: Route, source: ElkPoint, target: ElkPoint): Route {
  if (!source.x && !source.y && !target.x && !target.y) return route;
  return route.map((section, index) => {
    const first = index === 0;
    const last = index === route.length - 1;
    if (section.length === 2 && first && last) {
      const [a, b] = section;
      const start = { x: a.x + source.x, y: a.y + source.y };
      const end = { x: b.x + target.x, y: b.y + target.y };
      return a.y === b.y
        ? [start, { x: (a.x + b.x) / 2, y: start.y }, { x: (a.x + b.x) / 2, y: end.y }, end]
        : [start, { x: start.x, y: (a.y + b.y) / 2 }, { x: end.x, y: (a.y + b.y) / 2 }, end];
    }
    if (section.length < 2) return section;
    const end = section.length - 1;
    return [
      ...(first ? moveEnd(section[0], section[1], source) : [section[0]]),
      ...section.slice(1, end),
      ...(last ? moveEnd(section[end], section[end - 1], target).reverse() : [section[end]]),
    ];
  });
}
