import assert from "node:assert/strict";
import { test } from "node:test";
import {
  FIT_MAX_ZOOM,
  FOCUS_MARGIN,
  FOCUS_READABLE_ZOOM,
  OVERLAY_TOP_CLEARANCE,
  PANEL_CLEARANCE_GAP,
  PANEL_TOP_INSET,
  READABLE_ZOOM,
  computeDiagramFit,
  computeFocusNodeViewport,
  isContentCard,
  measureViewportVisibility,
  needsOverlayRefit,
  overlayTopClearance,
  unionBounds,
  viewportStatusText,
  type AutoFitState,
} from "../../src/studio/src/uml/uml-viewport.js";
import type { Rectangle } from "../../src/studio/src/uml/uml-geometry.js";
import type { UmlCard } from "../../src/studio/src/uml/uml-layout.js";

// Typical canvas dimensions inside a 1366x768 laptop window with the Inspector open.
const LAPTOP_CANVAS = { width: 760, height: 580 };

function gridCards(count: number, columns: number, width = 224, height = 96, gap = 32): Rectangle[] {
  return Array.from({ length: count }, (_, index) => ({
    x: (index % columns) * (width + gap),
    y: Math.floor(index / columns) * (height + gap),
    width,
    height,
  }));
}

test("small diagram that fits at readable zoom is centered with no warning", () => {
  const cards = gridCards(4, 2);
  const bounds = unionBounds(cards);
  const fit = computeDiagramFit(bounds, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(fit);
  assert.equal(fit.clipped, false);
  assert.ok(fit.viewport.zoom >= READABLE_ZOOM && fit.viewport.zoom <= FIT_MAX_ZOOM);

  const visibility = measureViewportVisibility(cards, fit.viewport, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.equal(visibility.visible, 4);
  assert.equal(visibility.partiallyVisible, 0);
  assert.equal(visibility.total, 4);
  assert.equal(visibility.readable, true);
  assert.equal(viewportStatusText(visibility), null);
});

test("medium 8-component diagram never shrinks below readable zoom at laptop size (#3233)", () => {
  const cards = gridCards(8, 4);
  const bounds = unionBounds(cards);
  const fit = computeDiagramFit(bounds, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(fit);
  assert.equal(fit.viewport.zoom, READABLE_ZOOM);
  // A 19px card name line remains >= 15.2px high rather than shrinking to ~9px.
  assert.ok(19 * fit.viewport.zoom >= 15);
  assert.equal(fit.clipped, true);

  const visibility = measureViewportVisibility(cards, fit.viewport, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(visibility.visible < 8);
  const status = viewportStatusText(visibility);
  assert.ok(status && status.includes(`Showing ${visibility.visible} of 8 cards at 80%`));
});

test("large 180-component diagram keeps readable scale, unobstructed first row, and honest count (#3233)", () => {
  const cards = gridCards(180, 15);
  const bounds = unionBounds(cards);
  const fit = computeDiagramFit(bounds, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(fit);
  assert.equal(fit.clipped, true);
  assert.equal(fit.viewport.zoom, READABLE_ZOOM);
  // At 0.06 zoom a 19px name line shrank to 1.14px; at READABLE_ZOOM it stays >= 15.2px.
  assert.ok(19 * fit.viewport.zoom >= 15);

  const first = cards[0];
  const screenLeft = first.x * fit.viewport.zoom + fit.viewport.x;
  const screenTop = first.y * fit.viewport.zoom + fit.viewport.y;
  const screenRight = screenLeft + first.width * fit.viewport.zoom;
  const screenBottom = screenTop + first.height * fit.viewport.zoom;
  assert.ok(screenLeft >= 0 && screenRight <= LAPTOP_CANVAS.width);
  assert.ok(screenTop >= OVERLAY_TOP_CLEARANCE && screenBottom <= LAPTOP_CANVAS.height);

  const visibility = measureViewportVisibility(cards, fit.viewport, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(visibility.visible > 0 && visibility.visible < 180);
  const status = viewportStatusText(visibility);
  assert.ok(status && status.includes(`Showing ${visibility.visible} of 180 cards at 80%`));
});

test("wide Explore interface diagram anchors top-left at readable scale and reports partial view (#3233)", () => {
  // Wide classifier + row of data-type cards extending beyond laptop width.
  const cards: Rectangle[] = [
    { x: 0, y: 0, width: 244, height: 112 },
    { x: 320, y: 0, width: 160, height: 110 },
    { x: 560, y: 0, width: 244, height: 112 },
    { x: 0, y: 170, width: 880, height: 340 },
    { x: 0, y: 560, width: 260, height: 180 },
    { x: 300, y: 560, width: 260, height: 180 },
    { x: 600, y: 560, width: 260, height: 180 },
    { x: 900, y: 560, width: 260, height: 180 },
  ];
  const fit = computeDiagramFit(unionBounds(cards), LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(fit);
  assert.equal(fit.clipped, true);
  assert.equal(fit.viewport.zoom, READABLE_ZOOM);
  const visibility = measureViewportVisibility(cards, fit.viewport, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(visibility.visible < cards.length);
  assert.match(viewportStatusText(visibility) ?? "", /Showing \d+ of 8 cards at 80%/);
});

test("negative: manual zoom-out warns even when all cards fit, and partial clips never count as visible", () => {
  const cards = gridCards(180, 15);
  const zoomedOut = { x: 20, y: 20, zoom: 0.06 };
  const visibility = measureViewportVisibility(cards, zoomedOut, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.equal(visibility.visible, 180);
  assert.equal(visibility.readable, false);
  assert.match(viewportStatusText(visibility) ?? "", /All 180 cards in view at 6%.*zoom in/i);

  // Partially clipped card is counted in partiallyVisible, not visible.
  const edgeCard: Rectangle[] = [
    { x: 0, y: 0, width: 200, height: 100 },
    { x: 680, y: 0, width: 200, height: 100 },
  ];
  const partial = measureViewportVisibility(edgeCard, { x: 0, y: 0, zoom: 1 }, 760, 580);
  assert.equal(partial.visible, 1);
  assert.equal(partial.partiallyVisible, 1);
  assert.match(viewportStatusText(partial) ?? "", /Showing 1 of 2 cards at 100%/);

  // Empty bounds or unmeasured viewport never fabricate a fit or completeness claim.
  assert.equal(computeDiagramFit(null, 760, 580), null);
  assert.equal(computeDiagramFit({ x: 0, y: 0, width: 100, height: 100 }, 0, 580), null);
  assert.equal(unionBounds([]), null);
  assert.equal(unionBounds([{ x: 0, y: 0, width: 0, height: 0 }]), null);
  const empty = measureViewportVisibility([], { x: 0, y: 0, zoom: 1 }, 760, 580);
  assert.equal(viewportStatusText(empty), null);
  const unmeasured = measureViewportVisibility(edgeCard, { x: 0, y: 0, zoom: 1 }, 0, 0);
  assert.equal(unmeasured.visible, 0);
  assert.equal(unmeasured.total, 2);
  assert.match(viewportStatusText(unmeasured) ?? "", /Showing 0 of 2/);
});

test("focusing a huge card keeps readable zoom and anchors below the top-left overlay (#3233)", () => {
  const tallCard: Rectangle = { x: 100, y: 200, width: 920, height: 900 };
  // Without overlay: keeps compact FOCUS_MARGIN (12px).
  const noOverlay = computeFocusNodeViewport(tallCard, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(noOverlay);
  assert.equal(noOverlay.zoom, FOCUS_READABLE_ZOOM);
  assert.equal(noOverlay.x, FOCUS_MARGIN - tallCard.x * FOCUS_READABLE_ZOOM);
  assert.equal(noOverlay.y, FOCUS_MARGIN - tallCard.y * FOCUS_READABLE_ZOOM);

  // With mounted overlay (measured 36px panel at 15px inset, and wrapped 68px panel):
  for (const measuredHeight of [0, 36, 68]) {
    const clearance = overlayTopClearance(measuredHeight);
    const vp = computeFocusNodeViewport(tallCard, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height, { topClearance: clearance });
    assert.ok(vp);
    assert.equal(vp.zoom, FOCUS_READABLE_ZOOM);
    const headerTop = tallCard.y * vp.zoom + vp.y;
    const overlayBottom = measuredHeight > 0
      ? PANEL_TOP_INSET + measuredHeight + PANEL_CLEARANCE_GAP
      : OVERLAY_TOP_CLEARANCE;
    assert.ok(headerTop >= overlayBottom, `headerTop ${headerTop} must stay below overlayBottom ${overlayBottom}`);
    assert.equal(vp.x, FOCUS_MARGIN - tallCard.x * FOCUS_READABLE_ZOOM);
  }
  assert.equal(overlayTopClearance(null), FOCUS_MARGIN);
  assert.equal(overlayTopClearance(0), OVERLAY_TOP_CLEARANCE);
  assert.equal(computeFocusNodeViewport(null, 760, 580), null);

  // A short card centered in a tight pane must also stay strictly below the overlay.
  const shortCard: Rectangle = { x: 0, y: 0, width: 224, height: 112 };
  const clearance = overlayTopClearance(68);
  const tightVp = computeFocusNodeViewport(shortCard, 760, 140, { topClearance: clearance });
  assert.ok(tightVp);
  assert.ok(shortCard.y * tightVp.zoom + tightVp.y >= clearance);
});

test("isContentCard excludes structural backdrops from visibility counts", () => {
  const backdropKinds = ["package", "layer", "interface-row"] as const;
  for (const kind of backdropKinds) {
    assert.equal(isContentCard({ id: kind, kind } as UmlCard), false);
  }
  const contentKinds = ["component", "surface", "classifier", "joint", "type", "entity"] as const;
  for (const kind of contentKinds) {
    assert.equal(isContentCard({ id: kind, kind } as UmlCard), true);
  }
});

test("tight-margin diagram fits whole at readable zoom instead of clipping unnecessarily", () => {
  // 880x500 fits inside 760x580? No (880 * 0.8 = 704 <= 748, 500 * 0.8 = 400 <= 568).
  // With 10% padding on each side, usable width is 760 * 0.8 = 608 -> 608 / 880 = 0.69 < 0.8.
  // With tight 6px margin, usable width is 748 -> 748 / 880 = 0.85 >= 0.8 -> fits whole at 0.8!
  const bounds: Rectangle = { x: 0, y: 0, width: 880, height: 500 };
  const fit = computeDiagramFit(bounds, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(fit);
  assert.equal(fit.clipped, false);
  assert.equal(fit.viewport.zoom, READABLE_ZOOM);
});

test("wrapped status panel triggers automatic refit until user pans or zooms (#3233)", () => {
  const cards = gridCards(180, 15);
  const bounds = unionBounds(cards);
  const initial = computeDiagramFit(bounds, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height);
  assert.ok(initial && initial.clipped);
  let state: AutoFitState = { kind: "diagram", appliedClearance: OVERLAY_TOP_CLEARANCE, userMoved: false };

  // Panel wrapped to 68px tall (extends to 15 + 68 = 83px > initial 72px reservation).
  const refitClearance = needsOverlayRefit(state, 68);
  assert.equal(refitClearance, PANEL_TOP_INSET + 68 + PANEL_CLEARANCE_GAP);
  const refitted = computeDiagramFit(bounds, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height, { topMargin: refitClearance });
  assert.ok(refitted);
  assert.ok(cards[0].y * refitted.viewport.zoom + refitted.viewport.y >= PANEL_TOP_INSET + 68);
  state = { ...state, appliedClearance: refitClearance };

  // Same or smaller overlay height does not refit again (no jitter).
  assert.equal(needsOverlayRefit(state, 68), null);
  assert.equal(needsOverlayRefit(state, 36), null);

  // Manual pan/zoom disables subsequent automatic refits even if the panel grows taller.
  state = { ...state, userMoved: true };
  assert.equal(needsOverlayRefit(state, 110), null);

  // Node focus also refits when the overlay grows past fallback clearance, then respects user moves.
  const tallCard: Rectangle = { x: 100, y: 200, width: 920, height: 900 };
  let nodeState: AutoFitState = { kind: "node", nodeId: "tall", appliedClearance: OVERLAY_TOP_CLEARANCE, userMoved: false };
  const nodeClearance = needsOverlayRefit(nodeState, 68);
  assert.equal(nodeClearance, PANEL_TOP_INSET + 68 + PANEL_CLEARANCE_GAP);
  const nodeRefitted = computeFocusNodeViewport(tallCard, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height, { topClearance: nodeClearance });
  assert.ok(nodeRefitted);
  assert.ok(tallCard.y * nodeRefitted.zoom + nodeRefitted.y >= PANEL_TOP_INSET + 68);
  nodeState = { ...nodeState, appliedClearance: nodeClearance, userMoved: true };
  assert.equal(needsOverlayRefit(nodeState, 110), null);

  // Saved viewport (state === null) never auto-refits.
  assert.equal(needsOverlayRefit(null, 110), null);

  // A normal card with a large bounds.y stays vertically centered below the overlay.
  const lowerCard: Rectangle = { x: 0, y: 800, width: 224, height: 112 };
  const centered = computeFocusNodeViewport(lowerCard, LAPTOP_CANVAS.width, LAPTOP_CANVAS.height, { topClearance: 91 });
  assert.ok(centered);
  const screenTop = lowerCard.y * centered.zoom + centered.y;
  assert.ok(screenTop > 91, `expected lowerCard to center below 91px, got ${screenTop}`);
});
