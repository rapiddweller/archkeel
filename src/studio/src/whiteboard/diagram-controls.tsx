import { useEffect, useRef, type ReactNode } from "react";
import {
  getNodesBounds, getViewportForBounds, Panel, useNodesInitialized, useReactFlow, useStore,
} from "@xyflow/react";
import type { EdgeBundle, FacetId, NeighborFocus } from "../workspace/contracts.js";
import type { MapEdge, MapResponse, StudioItem } from "../model/studio-model.js";
import { system } from "../workspace/workspace-state.js";
import { fileLabel, itemName } from "./card-details.js";
import type { LayoutOrientation } from "./layout.js";
import type { MapNode } from "./nodes.js";

// A fit never shrinks a card name below about 10 px (13 px at zoom 0.8): a large system is panned, not squeezed.
export const READABLE_ZOOM = 0.8;
export const fitViewOptions = { padding: 0.13, minZoom: READABLE_ZOOM, maxZoom: 1.15 };
const VIEW_MARGIN = 24;

export interface FitRequest {
  readonly seq: number;
  readonly kind: "scope" | "selected" | "matches" | "group" | "orientation";
  readonly ids?: readonly string[];
  readonly targetOrientation?: LayoutOrientation;
}

export interface CardVisibility {
  readonly visible: number;
  readonly total: number;
  readonly clipped: number;
}

export function countVisibleCards(
  nodes: readonly MapNode[],
  viewport: readonly [number, number, number],
  size: { readonly width: number; readonly height: number },
): CardVisibility {
  const [tx, ty, zoom] = viewport;
  const byId = new Map(nodes.map(node => [node.id, node]));
  const absCache = new Map<string, { x: number; y: number }>();
  const resolvePosition = (node: MapNode): { x: number; y: number } => {
    const cached = absCache.get(node.id);
    if (cached) return cached;
    let x = node.position.x;
    let y = node.position.y;
    if (node.parentId) {
      const parent = byId.get(node.parentId);
      if (parent) {
        const offset = resolvePosition(parent);
        x += offset.x;
        y += offset.y;
      }
    }
    const point = { x, y };
    absCache.set(node.id, point);
    return point;
  };
  let total = 0;
  let visible = 0;
  for (const node of nodes) {
    if (node.type === "scopeGroup" && !node.data.collapsed) continue;
    total += 1;
    if (size.width <= 0 || size.height <= 0) continue;
    const width = node.width ?? (typeof node.style?.width === "number" ? node.style.width : 0);
    const height = node.height ?? (typeof node.style?.height === "number" ? node.style.height : 0);
    const pos = resolvePosition(node);
    const left = pos.x * zoom + tx;
    const top = pos.y * zoom + ty;
    const right = (pos.x + width) * zoom + tx;
    const bottom = (pos.y + height) * zoom + ty;
    if (left >= -2 && top >= -2 && right <= size.width + 2 && bottom <= size.height + 2) {
      visible += 1;
    }
  }
  return { visible, total, clipped: Math.max(0, total - visible) };
}

export function InitialView({
  viewport, viewportRestoreKey = 0, historyRestoreKey = 0, focusId, fitRequest, fitReady = true,
  onFitApplied, onViewportChange,
}: {
  viewport?: { x: number; y: number; zoom: number } | null;
  viewportRestoreKey?: number;
  historyRestoreKey?: number;
  focusId?: string | null;
  fitRequest: FitRequest | null;
  fitReady?: boolean;
  onFitApplied?: (seq: number) => void;
  onViewportChange?: (viewport: { x: number; y: number; zoom: number }) => void;
}) {
  const initialized = useNodesInitialized();
  const { getNodes, getNodesBounds: boundsOf, setViewport, getViewport, fitView } = useReactFlow();
  const width = useStore(state => state.width);
  const height = useStore(state => state.height);
  const fittedSize = useRef<{ width: number; height: number } | null>(null);
  const appliedRestoreKey = useRef(viewportRestoreKey);
  const appliedHistoryKey = useRef(0);
  const appliedFitSeq = useRef(0);

  useEffect(() => {
    if (!initialized || !viewport) return;
    const drawerBumped = viewportRestoreKey > 0 && viewportRestoreKey !== appliedRestoreKey.current;
    const historyBumped = historyRestoreKey > 0 && historyRestoreKey !== appliedHistoryKey.current;
    if (!drawerBumped && !historyBumped) return;
    if (drawerBumped) appliedRestoreKey.current = viewportRestoreKey;
    if (historyBumped) appliedHistoryKey.current = historyRestoreKey;
    void setViewport(viewport);
  }, [historyRestoreKey, initialized, setViewport, viewport, viewportRestoreKey]);

  useEffect(() => {
    if (!initialized || !fitRequest || fitRequest.seq === appliedFitSeq.current || width === 0 || height === 0) return;
    if ((fitRequest.kind === "orientation" || fitRequest.kind === "matches") && !fitReady) return;
    appliedFitSeq.current = fitRequest.seq;
    fittedSize.current = { width, height };
    onFitApplied?.(fitRequest.seq);
    const allNodes = getNodes();
    if (!allNodes.length) return;
    if (fitRequest.kind === "scope") {
      const top = allNodes.filter(node => !node.parentId);
      const bounds = getNodesBounds(top.length ? top : allNodes);
      const fitted = getViewportForBounds(bounds, width, height, 0.06, fitViewOptions.maxZoom, 0.08);
      void setViewport(fitted, { duration: 180 }).then(() => onViewportChange?.(getViewport()));
      return;
    }
    if (fitRequest.kind === "orientation") {
      const top = allNodes.filter(node => !node.parentId);
      const bounds = getNodesBounds(top.length ? top : allNodes);
      const fitted = getViewportForBounds(bounds, width, height, 0.06, fitViewOptions.maxZoom, 0.1);
      if (fitted.zoom >= READABLE_ZOOM) {
        void setViewport(fitted, { duration: 180 }).then(() => onViewportChange?.(getViewport()));
      } else {
        const scaledWidth = bounds.width * READABLE_ZOOM;
        const x = scaledWidth <= width - 2 * VIEW_MARGIN
          ? (width - scaledWidth) / 2 - bounds.x * READABLE_ZOOM
          : VIEW_MARGIN - bounds.x * READABLE_ZOOM;
        void setViewport(
          { x, y: VIEW_MARGIN - bounds.y * READABLE_ZOOM, zoom: READABLE_ZOOM },
          { duration: 180 },
        ).then(() => onViewportChange?.(getViewport()));
      }
      return;
    }
    const targetIds = new Set(fitRequest.ids ?? []);
    const targets = allNodes.filter(node => targetIds.has(node.id));
    if (targets.length) {
      void fitView({ ...fitViewOptions, duration: 180, nodes: targets }).then(() => onViewportChange?.(getViewport()));
    }
  }, [fitReady, fitRequest, fitView, getNodes, getViewport, height, initialized, onFitApplied, onViewportChange, setViewport, width]);

  useEffect(() => {
    if (!initialized || width === 0 || height === 0) return;
    if (fitRequest && fitRequest.seq !== appliedFitSeq.current) return;
    const previous = fittedSize.current;
    if (previous && (!focusId || (previous.width === width && previous.height === height))) return;
    const top = getNodes().filter(node => !node.parentId);
    if (!top.length) return;
    fittedSize.current = { width, height };
    if (viewport) {
      void setViewport(viewport);
      return;
    }
    const bounds = getNodesBounds(top);
    const scale = Math.min(width / bounds.width, height / bounds.height);
    const padding = scale < 1 ? "6px" : fitViewOptions.padding;
    const fitted = getViewportForBounds(bounds, width, height, 0.06, fitViewOptions.maxZoom, padding);
    if (fitted.zoom >= READABLE_ZOOM) {
      void setViewport(fitted).then(() => onViewportChange?.(getViewport()));
      return;
    }
    if (focusId && getNodes().some(node => node.id === focusId)) {
      const anchor = boundsOf([focusId]);
      void setViewport({
        x: width / 2 - (anchor.x + anchor.width / 2) * READABLE_ZOOM,
        y: height / 2 - (anchor.y + anchor.height / 2) * READABLE_ZOOM,
        zoom: READABLE_ZOOM,
      });
      return;
    }
    const scaledWidth = bounds.width * READABLE_ZOOM;
    const x = scaledWidth <= width - 2 * VIEW_MARGIN
      ? (width - scaledWidth) / 2 - bounds.x * READABLE_ZOOM
      : VIEW_MARGIN - bounds.x * READABLE_ZOOM;
    void setViewport({ x, y: VIEW_MARGIN - bounds.y * READABLE_ZOOM, zoom: READABLE_ZOOM })
      .then(() => onViewportChange?.(getViewport()));
  }, [boundsOf, fitRequest, focusId, getNodes, getViewport, height, initialized, onViewportChange, setViewport, viewport, width]);
  return null;
}

export function VisibilityTracker({ nodes, onChange }: { nodes: readonly MapNode[]; onChange(v: CardVisibility): void }) {
  const width = useStore(state => state.width);
  const height = useStore(state => state.height);
  const transform = useStore(state => state.transform);
  const lastRef = useRef<CardVisibility>({ visible: 0, total: 0, clipped: 0 });
  useEffect(() => {
    const next = countVisibleCards(nodes, transform, { width, height });
    const prev = lastRef.current;
    if (prev.visible !== next.visible || prev.total !== next.total || prev.clipped !== next.clipped) {
      lastRef.current = next;
      onChange(next);
    }
  }, [height, nodes, onChange, transform, width]);
  return null;
}

const ORIENTATIONS: readonly { id: LayoutOrientation; label: string; aria: string }[] = [
  { id: "auto", label: "Auto", aria: "Automatic layout orientation" },
  { id: "lr", label: "LR", aria: "Left-to-right layout" },
  { id: "tb", label: "TB", aria: "Top-to-bottom layout" },
];

export interface DiagramControlsProps {
  orientation: LayoutOrientation;
  onOrientationChange(next: LayoutOrientation): void;
  hasSelection: boolean;
  onFitScope(): void;
  onFitSelected(): void;
  canCollapseAll: boolean;
  canExpandAll: boolean;
  onCollapseAll(): void;
  onExpandAll(): void;
  search: string;
  onSearchChange(next: string): void;
  matchCount: number;
  hiddenMatchCount?: number;
  totalItems: number;
  onFitMatches(): void;
  visibility: CardVisibility;
}

export function DiagramControls({
  orientation, onOrientationChange, hasSelection, onFitScope, onFitSelected,
  canCollapseAll, canExpandAll, onCollapseAll, onExpandAll,
  search, onSearchChange, matchCount, hiddenMatchCount = 0, totalItems, onFitMatches, visibility,
}: DiagramControlsProps) {
  const hasQuery = search.trim().length > 0;
  return <div className="ak-diagram-controls" role="toolbar" aria-label="Diagram controls">
    <div className="ak-control-group ak-orientation-group" role="group" aria-label="Layout orientation">
      {ORIENTATIONS.map(option => (
        <button key={option.id} type="button" data-orientation={option.id}
          aria-pressed={orientation === option.id} aria-label={option.aria} title={option.aria}
          onClick={() => onOrientationChange(option.id)}>{option.label}</button>
      ))}
    </div>
    <div className="ak-control-group" role="group" aria-label="Viewport fit">
      <button type="button" className="ak-fit-scope" aria-label="Fit entire visible scope"
        title="Fit entire visible scope" onClick={onFitScope}>Fit scope</button>
      <button type="button" className="ak-fit-selected" aria-label="Fit selected component"
        title="Fit selected component" disabled={!hasSelection} onClick={onFitSelected}>Fit selected</button>
    </div>
    {visibility.clipped > 0 && <span className="ak-wb-clipped-count" role="status" data-clipped="true">
      Showing {visibility.visible} of {visibility.total} cards
    </span>}
    {(canCollapseAll || canExpandAll) && <div className="ak-control-group" role="group" aria-label="Group expansion">
      {canExpandAll && <button type="button" className="ak-expand-all" aria-label="Expand all groups"
        onClick={onExpandAll}>Expand all</button>}
      {canCollapseAll && <button type="button" className="ak-collapse-all" aria-label="Collapse all groups"
        onClick={onCollapseAll}>Collapse all</button>}
    </div>}
    <div className="ak-diagram-search-box">
      <input type="search" className="ak-diagram-search" aria-label="Search in scope" placeholder="Search in scope…"
        value={search} onChange={event => onSearchChange(event.currentTarget.value)}
        onKeyDown={event => {
          if (event.key === "Enter" && matchCount > 0) { event.preventDefault(); onFitMatches(); }
          else if (event.key === "Escape" && hasQuery) { event.stopPropagation(); onSearchChange(""); }
        }} />
      {hasQuery && <>
        <span className="ak-search-status" role="status">
          {matchCount > 0
            ? hiddenMatchCount > 0
              ? `${matchCount} of ${totalItems} matching (${hiddenMatchCount} hidden)`
              : `${matchCount} of ${totalItems} matching`
            : "No matches in scope"}
        </span>
        {matchCount > 0 && <button type="button" className="ak-fit-matches" aria-label="Fit search matches"
          onClick={onFitMatches}>Fit matches</button>}
        <button type="button" className="ak-search-clear" aria-label="Clear scope search"
          onClick={() => onSearchChange("")}>×</button>
      </>}
    </div>
  </div>;
}

export function ConnectionToolbar({
  discovery, reading, fileFocus, facet, anchor, anchorItem, anchors,
  anchoredCount, focusedCount, offset, chunkSize, wholeMap, focusMode, totalLines,
  onChooseAnchor, onChunkChange, onToggleWholeMap,
}: {
  discovery: boolean; reading: boolean; fileFocus: boolean; facet: FacetId;
  anchor: string | null; anchorItem: StudioItem | undefined;
  anchors: readonly { item: StudioItem; count: number }[];
  anchoredCount: number; focusedCount: number; offset: number; chunkSize: number;
  wholeMap: boolean; focusMode: NeighborFocus; totalLines: number;
  onChooseAnchor(id: string | null): void;
  onChunkChange(next: { anchor: string; offset: number }): void;
  onToggleWholeMap(): void;
}) {
  return <div className="ak-connection-toolbar" role="group" aria-label="Connection view">
    {discovery && <button type="button" onClick={() => onChooseAnchor(null)}>Back to System overview</button>}
    {reading && <>
      {fileFocus ? <strong>{anchorItem ? fileLabel(anchorItem) : null}</strong>
        : <label>Focus <select aria-label="Connection anchor" value={anchor ?? ""} onChange={event => {
          const item = anchors.find(({ item }) => item.id === event.currentTarget.value)?.item;
          if (item) onChooseAnchor(item.id);
        }}>{anchors.map(({ item, count }) => <option key={item.id} value={item.id}>{itemName(item)} ({count})</option>)}</select></label>}
      {fileFocus && !anchoredCount
        ? <span>{facet === "structure" ? "Folder contents" : "No visible links for this file"}</span>
        : <span aria-live="polite">{anchoredCount ? `${offset + 1}–${offset + focusedCount}` : "0"} of {anchoredCount} connections</span>}
      {anchoredCount > chunkSize && anchor && <>
        <button type="button" aria-label="Previous connections" disabled={offset === 0}
          onClick={() => onChunkChange({ anchor, offset: Math.max(0, offset - chunkSize) })}>←</button>
        <button type="button" aria-label="Next connections" disabled={offset + chunkSize >= anchoredCount}
          onClick={() => onChunkChange({ anchor, offset: offset + chunkSize })}>→</button>
      </>}
    </>}
    {!discovery && fileFocus && reading && (
      <button type="button" onClick={() => onChooseAnchor(null)}>Full diagram</button>
    )}
    {!fileFocus && <button type="button" onClick={onToggleWholeMap}>
      {wholeMap ? "Focus connections" : focusMode === "all" ? `Full diagram (${totalLines})` : `All filtered connections (${anchoredCount})`}
    </button>}
  </div>;
}

export function PageCountBar({
  facet, facetLabel, response, pageGroups, selectedId, focusMode, reading,
  focusedLines, anchoredLines, totalLines, drawnCount, underlyingSites,
  grouped, hasLayout, empty, zeroHint, truncatedScope, omittedByFilter,
  internalCount, shownInternal, notDrawn, untargetedSites, undrawnReasons,
  overview, showFitGroup, action, onSelectGroup,
}: {
  facet: FacetId; facetLabel: string; response: Pick<MapResponse, "parent">;
  pageGroups: readonly StudioItem[]; selectedId: string | null; focusMode: NeighborFocus;
  reading: boolean; focusedLines: number; anchoredLines: number; totalLines: number;
  drawnCount: number; underlyingSites: number; grouped: boolean; hasLayout: boolean;
  empty: boolean; zeroHint: string | null; truncatedScope: boolean; omittedByFilter: number;
  internalCount: number; shownInternal: number;
  notDrawn: { otherFacet: number; publisher: number; missingEndpoint: number };
  untargetedSites: number; undrawnReasons: ReadonlyMap<string, number>;
  overview: boolean; showFitGroup: boolean; action: ReactNode;
  onSelectGroup(group: StudioItem): void;
}) {
  return <div className="ak-wb-page-count">
    {facet !== "structure" && <details className="ak-relation-counts">
      <summary>{focusedLines} {focusMode === "all" && !reading ? "lines" : `of ${totalLines} lines`}
        {truncatedScope ? " · incomplete scope" : ""}</summary><span>
      {facetLabel} facet ({response.parent === system.id ? "system scope" : "component scope"}): {zeroHint ?? <>
        {focusMode !== "all" ? `${totalLines.toLocaleString()} lines on the full page`
          : facet === "imports"
            ? `${totalLines.toLocaleString()} ${reading ? "scope relationships" : "drawn relationships"} (${drawnCount.toLocaleString()} published import records)`
            : <>
              {drawnCount.toLocaleString()} {grouped
                ? facet === "declared" ? "permitted dependencies" : "drawn relationships"
                : hasLayout || empty ? "drawn relationships" : "in this facet"}
              {` (${underlyingSites.toLocaleString()} underlying sites)`}
              {grouped && hasLayout && ` (${totalLines.toLocaleString()} ${totalLines === 1 ? "line" : "lines"})`}
            </>}
      </>}
      {reading ? ` · ${focusedLines} on this page · ${anchoredLines - focusedLines} on other pages · ${omittedByFilter} outside ${focusMode === "all" ? "this neighborhood" : "the selected direction and anchor"}`
        : focusMode !== "all" && ` · ${focusedLines.toLocaleString()} visible lines · ${omittedByFilter.toLocaleString()} hidden by ${focusMode} filter`}
      {focusMode !== "all" && internalCount > 0 && ` · ${shownInternal.toLocaleString()} visible internal bundles · ${(internalCount - shownInternal).toLocaleString()} hidden`}
      {" · "}{notDrawn.otherFacet.toLocaleString()} in other facets
      {notDrawn.missingEndpoint > 0 && ` · ${notDrawn.missingEndpoint.toLocaleString()} omitted (endpoint off page)`}
      {untargetedSites > 0 && ` · ${untargetedSites.toLocaleString()} sites without a linked target`}
      {truncatedScope && " · truncated"}
    </span></details>}
    {action}
    {!overview && notDrawn.publisher > 0 && <details className="ak-wb-outside ak-wb-undrawn">
      <summary>{notDrawn.publisher.toLocaleString()} not drawn in this facet</summary>
      <dl>{Array.from(undrawnReasons, ([reason, count]) => <div key={reason}>
        <dt>{reason}</dt><dd>{count.toLocaleString()}</dd>
      </div>)}</dl>
    </details>}
    {showFitGroup && <select className="ak-wb-fit-group" aria-label="Fit group"
      value={pageGroups.some(group => group.id === selectedId) ? (selectedId ?? "") : ""}
      onChange={(event) => {
        const id = event.currentTarget.value;
        const group = pageGroups.find(candidate => candidate.id === id);
        if (group) onSelectGroup(group);
      }}>
      <option value="" disabled>Fit group</option>
      {pageGroups.map(group => <option key={group.id} value={group.id}>{itemName(group)}</option>)}
    </select>}
  </div>;
}

export function LinkPreviewPanel({
  preview, response, onClose, onSelectEdge, onSelectBundle,
}: {
  preview: EdgeBundle;
  response: Pick<MapResponse, "parent" | "snapshot" | "scope_chain" | "scope_complete" | "coverage">;
  onClose(): void; onSelectEdge(record: MapEdge): void; onSelectBundle(bundle: EdgeBundle): void;
}) {
  return <Panel position="top-right" className="ak-link-preview nodrag nopan nowheel">
    <section role="dialog" aria-label="Published relationship" onKeyDown={event => {
      if (event.key === "Escape") { event.stopPropagation(); onClose(); }
    }}>
      <button type="button" className="ak-link-close" aria-label="Close relationship" autoFocus onClick={onClose}>×</button>
      <h3>{itemName(preview.source)} → {itemName(preview.target)}</h3>
      <p>{preview.kind} · {preview.relations.length} published {preview.relations.length === 1 ? "record" : "records"}</p>
      <p>{response.scope_chain.at(-1)?.name ?? response.parent} · snapshot {response.snapshot.slice(0, 8)}
        {(!response.scope_complete || response.coverage?.complete !== true || response.coverage?.truncated) && " · incomplete"}</p>
      <ul>{preview.relations.map(record => <li key={record.id}>
        <button type="button" data-relation-id={record.id} onClick={() => onSelectEdge(record)}>
          {record.kind} · {record.resolution} · {record.count ?? 1} underlying <span>Inspect evidence →</span>
        </button>
        <details><summary>Published IDs</summary><code>{record.id}</code>
          {record.aggregate_id && <p>Aggregate <code>{record.aggregate_id}</code></p>}</details>
      </li>)}</ul>
      {preview.relations.length > 1 && <button type="button" onClick={() => onSelectBundle(preview)}>
        Inspect all records
      </button>}
    </section>
  </Panel>;
}
