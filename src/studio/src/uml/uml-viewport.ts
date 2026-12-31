import type { BoardViewport } from "../design-model/contracts.js";
import type { Rectangle } from "./uml-geometry.js";
import type { UmlCard } from "./uml-layout.js";

// Keep labels readable when fitting large diagrams (aligned with MapDiagram.tsx: 15px name -> 12px at 0.8).
// Users can still zoom out manually down to MIN_ZOOM to inspect macro shape.
export const READABLE_ZOOM = 0.8;
export const FOCUS_READABLE_ZOOM = 0.85;
export const FIT_MAX_ZOOM = 1.15;
export const FIT_MIN_ZOOM = 0.06;
export const FIT_PADDING = 0.1;
export const FIT_MARGIN = 24;
export const FOCUS_MARGIN = 12;
export const PANEL_TOP_INSET = 15;
export const PANEL_CLEARANCE_GAP = 8;
// Fallback clearance before ResizeObserver measures the mounted top-left status panel.
export const OVERLAY_TOP_CLEARANCE = 72;
const TIGHT_MARGIN = 6;
const VISIBLE_TOLERANCE = 1;
const READABLE_EPSILON = 0.005;

export interface AutoFitState {
  readonly kind: "diagram" | "node";
  readonly nodeId?: string;
  readonly appliedClearance: number;
  readonly userMoved: boolean;
}

export function overlayTopClearance(overlayHeight: number | null): number {
  if (overlayHeight === null) return FOCUS_MARGIN;
  if (overlayHeight <= 0) return OVERLAY_TOP_CLEARANCE;
  return Math.ceil(PANEL_TOP_INSET + overlayHeight + PANEL_CLEARANCE_GAP);
}

// Re-apply an automatic fit only while the user has not moved the viewport
// and the measured overlay grew past what was previously reserved.
export function needsOverlayRefit(state: AutoFitState | null, overlayHeight: number | null): number | null {
  if (!state || state.userMoved || overlayHeight === null || overlayHeight <= 0) return null;
  const clearance = overlayTopClearance(overlayHeight);
  return clearance > state.appliedClearance ? clearance : null;
}

export interface DiagramFit {
  readonly viewport: BoardViewport;
  readonly clipped: boolean;
}

export interface ViewportVisibility {
  readonly visible: number;
  readonly partiallyVisible: number;
  readonly total: number;
  readonly zoom: number;
  readonly readable: boolean;
}

export function isContentCard(card: UmlCard): boolean {
  return card.kind !== "package" && card.kind !== "layer" && card.kind !== "interface-row";
}

export function unionBounds(boxes: Iterable<Rectangle>): Rectangle | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const box of boxes) {
    if (box.width <= 0 && box.height <= 0) continue;
    minX = Math.min(minX, box.x);
    minY = Math.min(minY, box.y);
    maxX = Math.max(maxX, box.x + box.width);
    maxY = Math.max(maxY, box.y + box.height);
  }
  if (!Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

function centerViewport(bounds: Rectangle, width: number, height: number, zoom: number): BoardViewport {
  return {
    x: width / 2 - (bounds.x + bounds.width / 2) * zoom,
    y: height / 2 - (bounds.y + bounds.height / 2) * zoom,
    zoom,
  };
}

// Compute a readable fit viewport: whole and centered when it fits at READABLE_ZOOM,
// otherwise anchored at top-left at READABLE_ZOOM so labels stay legible and nothing starts clipped.
export function computeDiagramFit(
  bounds: Rectangle | null,
  width: number,
  height: number,
  options: { readableZoom?: number; maxZoom?: number; padding?: number; margin?: number; topMargin?: number } = {},
): DiagramFit | null {
  if (!bounds || width <= 0 || height <= 0 || bounds.width <= 0 || bounds.height <= 0) return null;
  const readableZoom = options.readableZoom ?? READABLE_ZOOM;
  const maxZoom = options.maxZoom ?? FIT_MAX_ZOOM;
  const padding = options.padding ?? FIT_PADDING;
  const margin = options.margin ?? FIT_MARGIN;

  const paddedWidth = Math.max(1, width * (1 - padding * 2));
  const paddedHeight = Math.max(1, height * (1 - padding * 2));
  const paddedZoom = Math.min(paddedWidth / bounds.width, paddedHeight / bounds.height);
  if (paddedZoom >= readableZoom) {
    return { viewport: centerViewport(bounds, width, height, Math.min(maxZoom, paddedZoom)), clipped: false };
  }

  // Give up the outer padding before declaring the diagram too large to fit at readable scale.
  const tightPad = Math.min(width, height) > TIGHT_MARGIN * 2 ? TIGHT_MARGIN : 0;
  const tightZoom = Math.min((width - tightPad * 2) / bounds.width, (height - tightPad * 2) / bounds.height);
  if (tightZoom >= readableZoom) {
    return { viewport: centerViewport(bounds, width, height, readableZoom), clipped: false };
  }

  const scaledWidth = bounds.width * readableZoom;
  const x = scaledWidth <= width - 2 * margin
    ? (width - scaledWidth) / 2 - bounds.x * readableZoom
    : margin - bounds.x * readableZoom;
  // Reserve room for the top-left partial-visibility bar when clipped so the first row stays unobstructed.
  const topMargin = options.topMargin ?? Math.max(margin, OVERLAY_TOP_CLEARANCE);
  return {
    viewport: { x, y: topMargin - bounds.y * readableZoom, zoom: readableZoom },
    clipped: true,
  };
}

// Frame a single card or layer at readable scale; anchor below the top-left overlay if taller/wider than the pane.
export function computeFocusNodeViewport(
  bounds: Rectangle | null,
  width: number,
  height: number,
  options: { minZoom?: number; maxZoom?: number; padding?: number; topClearance?: number } = {},
): BoardViewport | null {
  if (!bounds || width <= 0 || height <= 0 || bounds.width <= 0 || bounds.height <= 0) return null;
  const minZoom = options.minZoom ?? FOCUS_READABLE_ZOOM;
  const maxZoom = options.maxZoom ?? FIT_MAX_ZOOM;
  const padding = options.padding ?? FIT_PADDING;
  const topClearance = options.topClearance ?? FOCUS_MARGIN;
  const availableHeight = Math.max(1, height - topClearance - FOCUS_MARGIN);
  const usableWidth = Math.max(1, width * (1 - padding * 2));
  const usableHeight = Math.max(1, availableHeight * (1 - padding * 2));
  const fittedZoom = Math.min(usableWidth / bounds.width, usableHeight / bounds.height);
  const zoom = Math.max(minZoom, Math.min(maxZoom, fittedZoom));
  const centeredX = width / 2 - (bounds.x + bounds.width / 2) * zoom;
  const centeredY = topClearance + availableHeight / 2 - (bounds.y + bounds.height / 2) * zoom;
  const centeredScreenTop = bounds.y * zoom + centeredY;
  return {
    x: bounds.width * zoom > width - FOCUS_MARGIN * 2 ? FOCUS_MARGIN - bounds.x * zoom : centeredX,
    y: bounds.height * zoom > availableHeight || centeredScreenTop < topClearance
      ? topClearance - bounds.y * zoom
      : centeredY,
    zoom,
  };
}

export function measureViewportVisibility(
  boxes: readonly Rectangle[],
  viewport: BoardViewport,
  width: number,
  height: number,
): ViewportVisibility {
  const { x, y, zoom } = viewport;
  const total = boxes.length;
  const readable = zoom >= READABLE_ZOOM - READABLE_EPSILON;
  if (total === 0 || width <= 0 || height <= 0) {
    return { visible: 0, partiallyVisible: 0, total, zoom, readable };
  }
  let visible = 0;
  let partiallyVisible = 0;
  for (const box of boxes) {
    const left = box.x * zoom + x;
    const top = box.y * zoom + y;
    const right = left + box.width * zoom;
    const bottom = top + box.height * zoom;
    const full = left >= -VISIBLE_TOLERANCE && top >= -VISIBLE_TOLERANCE
      && right <= width + VISIBLE_TOLERANCE && bottom <= height + VISIBLE_TOLERANCE;
    if (full) {
      visible += 1;
    } else if (right > 0 && left < width && bottom > 0 && top < height) {
      partiallyVisible += 1;
    }
  }
  return { visible, partiallyVisible, total, zoom, readable };
}

export function viewportStatusText(visibility: ViewportVisibility): string | null {
  const { visible, total, zoom, readable } = visibility;
  if (total === 0) return null;
  const pct = Math.round(zoom * 100);
  if (visible < total) {
    return readable
      ? `Showing ${visible} of ${total} cards at ${pct}% · pan, zoom, or jump to a card`
      : `Showing ${visible} of ${total} cards · zoomed out to ${pct}% (labels below readable size)`;
  }
  if (!readable) {
    return `All ${total} cards in view at ${pct}% · zoom in or jump to a card to read labels`;
  }
  return null;
}
