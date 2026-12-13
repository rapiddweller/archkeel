import type { ElkPoint } from "elkjs";
import type { Route } from "./placement.js";

export type Rectangle = ElkPoint & { width: number; height: number };

// Single source of truth for UML card metrics shared by ELK layout sizing and rendered CSS custom properties.
export const UML_CARD_METRICS = {
  border: 2,
  componentWidth: 224,
  componentContextWidth: 184,
  componentHeight: 112,
  componentCompactHeight: 96,
  interfaceComponentWidth: 244,
  interfaceComponentHeight: 112,
  classifierMinWidth: 560,
  classifierMaxWidth: 880,
  operationStatusWidth: 146,
  classifierHeadHeight: 86,
  classifierSigPadY: 12,
  classifierSigPadX: 16,
  classifierSigRowHeight: 22,
  classifierSigGap: 6,
  classifierNoteHeight: 26,
  classifierCharWidth: 8.8,
  typeMinWidth: 204,
  typeHeadHeight: 62,
  typePadY: 8,
  typePadX: 12,
  typeRowHeight: 18,
  typeGap: 4,
  typeCharWidth: 7.4,
  surfaceHeadHeight: 86,
  surfaceRowHeight: 22,
  surfaceCaptionHeight: 54,
  surfacePadY: 14,
} as const;

export function classifierSize(
  operations: readonly string[],
  minWidth: number = UML_CARD_METRICS.classifierMinWidth,
  hasTypesNote = false,
) {
  const m = UML_CARD_METRICS;
  const maxOpWidth = operations.reduce(
    (max, op) => Math.max(max, Math.ceil(op.length * m.classifierCharWidth) + m.classifierSigPadX * 2 + m.operationStatusWidth + 12),
    0,
  );
  const width = Math.max(m.classifierMinWidth, minWidth, Math.min(m.classifierMaxWidth, maxOpWidth));
  const innerWidth = Math.max(200, width - m.classifierSigPadX * 2 - m.operationStatusWidth - 8);
  const charsPerLine = Math.max(24, Math.floor(innerWidth / m.classifierCharWidth));
  const wrappedLines = operations.reduce((total, op) => total + Math.max(1, Math.ceil(op.length / charsPerLine)), 0);
  const rowsHeight = operations.length
    ? wrappedLines * m.classifierSigRowHeight + (operations.length - 1) * m.classifierSigGap
    : m.classifierSigRowHeight;
  const noteHeight = hasTypesNote ? m.classifierSigGap + m.classifierNoteHeight : 0;
  return {
    width,
    height: m.border + m.classifierHeadHeight + m.classifierSigPadY * 2 + rowsHeight + noteHeight + 8,
  };
}

export function dataTypeSize(qualifiedName: string, lines: readonly string[]) {
  const m = UML_CARD_METRICS;
  const widest = Math.max(qualifiedName.length, ...lines.map(line => line.length));
  const rowsHeight = lines.length ? lines.length * m.typeRowHeight + lines.length * m.typeGap : 0;
  return {
    width: Math.max(m.typeMinWidth, Math.ceil(widest * m.typeCharWidth) + m.typePadX * 2 + 8),
    height: m.border + m.typePadY * 2 + m.typeHeadHeight + rowsHeight + 4,
  };
}

export function surfaceSize(operations: readonly { name: string }[]) {
  const m = UML_CARD_METRICS;
  const width = Math.max(m.componentWidth + 36, ...operations.map(({ name }) => Math.ceil((name.length + 2) * 8.2) + 32));
  const height = m.border + m.surfaceHeadHeight + m.surfacePadY * 2 + operations.length * m.surfaceRowHeight + m.surfaceCaptionHeight;
  return { width, height: Math.max(m.componentHeight, height) };
}

// Keep component cards concise by showing the first sentence (or lead-in clause before an enumeration colon).
// Full responsibility lists stay in the Inspector and card tooltip.
export function conciseSummary(text: string): string {
  const trimmed = text.trim();
  if (!trimmed) return "";
  const match = /^.+?[.!?](?=\s|$)/.exec(trimmed);
  const first = match ? match[0] : trimmed;
  if (first.length > 80) {
    const colon = first.indexOf(": ");
    if (colon >= 20 && colon <= 80) return `${first.slice(0, colon)}.`;
  }
  return first;
}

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
