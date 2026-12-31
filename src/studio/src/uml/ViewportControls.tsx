import { ControlButton, Controls, MiniMap, Panel, useNodesInitialized, useReactFlow, useStore } from "@xyflow/react";
import { useEffect, useMemo, useRef } from "react";
import type { BoardViewport } from "../design-model/contracts.js";
import type { Rectangle } from "./uml-geometry.js";
import {
  FOCUS_MARGIN, OVERLAY_TOP_CLEARANCE, computeDiagramFit, computeFocusNodeViewport,
  measureViewportVisibility, needsOverlayRefit, overlayTopClearance, unionBounds, viewportStatusText,
  type AutoFitState,
} from "./uml-viewport.js";

export interface CardEntry {
  readonly id: string;
  readonly label: string;
  readonly box: Rectangle;
}

export function ViewportSync({
  viewport, viewportRestoreKey = 0, onViewportChange, fitTrigger, fitNode, boxes, overlayHeight = null, userMovedVersion = 0,
}: {
  viewport?: BoardViewport | null;
  viewportRestoreKey?: number;
  onViewportChange?: (viewport: BoardViewport) => void;
  fitTrigger: number;
  fitNode?: string;
  boxes: ReadonlyMap<string, Rectangle>;
  overlayHeight?: number | null;
  userMovedVersion?: number;
}) {
  const initialized = useNodesInitialized();
  const { setViewport, getViewport } = useReactFlow();
  const width = useStore(state => state.width);
  const height = useStore(state => state.height);
  const didInitRef = useRef(false);
  const lastFitRef = useRef(fitTrigger);
  const lastUserMoveRef = useRef(userMovedVersion);
  const autoFitRef = useRef<AutoFitState | null>(null);

  useEffect(() => {
    if (userMovedVersion === lastUserMoveRef.current) return;
    lastUserMoveRef.current = userMovedVersion;
    if (autoFitRef.current && !autoFitRef.current.userMoved) {
      autoFitRef.current = { ...autoFitRef.current, userMoved: true };
    }
  }, [userMovedVersion]);

  useEffect(() => {
    if (!initialized || !viewport || viewportRestoreKey === 0) return;
    autoFitRef.current = null;
    void setViewport(viewport);
  }, [initialized, setViewport, viewport, viewportRestoreKey]);

  useEffect(() => {
    if (!initialized || didInitRef.current || width === 0 || height === 0) return;
    didInitRef.current = true;
    if (viewport) {
      autoFitRef.current = null;
      void setViewport(viewport);
      return;
    }
    const fit = computeDiagramFit(unionBounds(boxes.values()), width, height);
    if (!fit) return;
    autoFitRef.current = {
      kind: "diagram",
      appliedClearance: fit.clipped ? OVERLAY_TOP_CLEARANCE : FOCUS_MARGIN,
      userMoved: false,
    };
    void setViewport(fit.viewport).then(() => {
      onViewportChange?.(getViewport());
    });
  }, [initialized, width, height, viewport, boxes, setViewport, getViewport, onViewportChange]);

  useEffect(() => {
    if (!initialized || fitTrigger === lastFitRef.current) return;
    lastFitRef.current = fitTrigger;
    const nodeBox = fitNode ? boxes.get(fitNode) ?? null : null;
    const topClearance = overlayTopClearance(overlayHeight);
    if (nodeBox) {
      const target = computeFocusNodeViewport(nodeBox, width, height, { topClearance });
      if (!target) return;
      autoFitRef.current = { kind: "node", nodeId: fitNode, appliedClearance: topClearance, userMoved: false };
      void setViewport(target, { duration: 150 }).then(() => {
        onViewportChange?.(getViewport());
      });
      return;
    }
    const fit = computeDiagramFit(unionBounds(boxes.values()), width, height, {
      ...(overlayHeight !== null ? { topMargin: topClearance } : {}),
    });
    if (!fit) return;
    autoFitRef.current = {
      kind: "diagram",
      appliedClearance: fit.clipped
        ? (overlayHeight === null ? OVERLAY_TOP_CLEARANCE : topClearance)
        : FOCUS_MARGIN,
      userMoved: false,
    };
    void setViewport(fit.viewport, { duration: 150 }).then(() => {
      onViewportChange?.(getViewport());
    });
  }, [initialized, fitTrigger, fitNode, boxes, overlayHeight, getViewport, setViewport, width, height, onViewportChange]);

  useEffect(() => {
    if (!initialized || width === 0 || height === 0) return;
    const state = autoFitRef.current;
    const clearance = needsOverlayRefit(state, overlayHeight);
    if (!state || clearance === null) return;
    const target = state.kind === "node" && state.nodeId
      ? computeFocusNodeViewport(boxes.get(state.nodeId) ?? null, width, height, { topClearance: clearance })
      : computeDiagramFit(unionBounds(boxes.values()), width, height, { topMargin: clearance })?.viewport ?? null;
    if (!target) return;
    autoFitRef.current = { ...state, appliedClearance: clearance };
    void setViewport(target).then(() => {
      onViewportChange?.(getViewport());
    });
  }, [initialized, overlayHeight, boxes, width, height, setViewport, getViewport, onViewportChange]);

  return null;
}

export function ReadableControls({
  onFit, onUserZoom,
}: {
  onFit(): void;
  onUserZoom?(): void;
}) {
  // Replace Controls' built-in fit button because React Flow always runs raw fitView before onFitView.
  return <Controls showInteractive={false} showFitView={false} onZoomIn={onUserZoom} onZoomOut={onUserZoom}>
    <ControlButton onClick={onFit} title="Fit diagram at readable zoom" aria-label="Fit diagram at readable zoom">
      <svg viewBox="0 0 32 30" aria-hidden="true">
        <path d="M3.692 4.63c0-.53.4-.938.939-.938h5.215V0H4.708C2.13 0 0 2.054 0 4.63v5.216h3.692V4.631zM27.354 0h-5.2v3.692h5.17c.53 0 .984.4.984.939v5.215H32V4.631A4.624 4.624 0 0027.354 0zm.954 24.83c0 .532-.4.94-.939.94h-5.215v3.768h5.215c2.577 0 4.631-2.13 4.631-4.707v-5.139h-3.692v5.139zm-23.677.94c-.531 0-.939-.4-.939-.94v-5.138H0v5.139c0 2.577 2.13 4.707 4.708 4.707h5.138V25.77H4.631z" />
      </svg>
    </ControlButton>
  </Controls>;
}

export function ViewportOverlay({
  entries, onJump, onHeightChange,
}: {
  entries: readonly CardEntry[];
  onJump(id: string): void;
  onHeightChange?(height: number | null): void;
}) {
  const panelRef = useRef<HTMLDivElement | null>(null);
  const width = useStore(state => state.width);
  const height = useStore(state => state.height);
  const x = useStore(state => state.transform[0]);
  const y = useStore(state => state.transform[1]);
  const zoom = useStore(state => state.transform[2]);
  const boxes = useMemo(() => entries.map(entry => entry.box), [entries]);
  const sorted = useMemo(
    () => [...entries].sort((a, b) => a.label.localeCompare(b.label) || a.id.localeCompare(b.id)),
    [entries],
  );
  const visibility = useMemo(
    () => measureViewportVisibility(boxes, { x, y, zoom }, width, height),
    [boxes, x, y, zoom, width, height],
  );
  const status = viewportStatusText(visibility);
  useEffect(() => {
    if (!onHeightChange) return;
    if (!status) {
      onHeightChange(null);
      return;
    }
    const element = panelRef.current;
    if (!element) {
      onHeightChange(0);
      return;
    }
    const report = () => onHeightChange(Math.ceil(element.getBoundingClientRect().height));
    report();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(report);
    observer.observe(element);
    return () => observer.disconnect();
  }, [status, onHeightChange]);
  if (!status) return null;
  return <>
    <Panel ref={panelRef} position="top-left" className="ak-uml-viewport-status">
      <span role="status" data-visible-cards={visibility.visible} data-total-cards={visibility.total}>
        {status}
      </span>
      <select className="ak-uml-action" aria-label="Jump to card" value=""
        onChange={event => {
          const id = event.currentTarget.value;
          if (id) onJump(id);
        }}>
        <option value="" disabled>Jump to card ({entries.length})</option>
        {sorted.map(entry => <option key={entry.id} value={entry.id}>{entry.label}</option>)}
      </select>
    </Panel>
    {visibility.visible < visibility.total && (
      <MiniMap position="top-right" pannable zoomable nodeColor="var(--accent-text)"
        maskColor="color-mix(in srgb, var(--surface-0) 68%, transparent)" />
    )}
  </>;
}
