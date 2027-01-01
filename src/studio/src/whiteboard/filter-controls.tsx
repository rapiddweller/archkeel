import type { ArtifactKind, MapEdge, StudioItem } from "../model/studio-model.js";
import type { NeighborFocus, WhiteboardProps } from "../workspace/contracts.js";

type ScopeDepth = NonNullable<WhiteboardProps["depth"]>;
import {
  edgeEvidenceKind,
  type BoundaryFilter,
  type DistanceFilter,
  type EmptyStateAction,
  type EmptyStateDiagnosis,
  type EvidenceKindToggle,
  type FilterCompositionResult,
} from "./relations.js";

const DIRECTION_OPTIONS: readonly { readonly id: NeighborFocus; readonly label: string }[] = [
  { id: "all", label: "All" },
  { id: "both", label: "Both" },
  { id: "in", label: "Incoming" },
  { id: "out", label: "Outgoing" },
];

const KIND_LABELS: Readonly<Record<EvidenceKindToggle, { readonly label: string; readonly title: string }>> = {
  imports: { label: "Imports", title: "Static import evidence (kept distinct from calls)" },
  calls: { label: "Calls", title: "Call-site evidence (kept distinct from imports)" },
  declared: { label: "Declared", title: "Declared contract grants" },
  interfaces: { label: "Interfaces", title: "Declared interface links" },
};

const REASON_TAGS: Readonly<Record<EmptyStateDiagnosis["reason"], string>> = {
  zero_observed: "Zero observed",
  filtered_out: "Filtered out",
  excluded_tests: "Tests excluded",
  unresolved_evidence: "Unresolved evidence",
  unavailable_analysis: "Analysis unavailable",
  external_only: "External / boundary",
  unloaded_results: "Incomplete / unloaded",
  missing_endpoint: "Missing endpoint",
};

export interface FilterControlsProps {
  readonly artifact: ArtifactKind;
  readonly availableKinds: readonly EvidenceKindToggle[];
  readonly selectedKinds: ReadonlySet<EvidenceKindToggle>;
  readonly onToggleKind: (kind: EvidenceKindToggle) => void;
  readonly direction: NeighborFocus;
  readonly onDirectionChange: (direction: NeighborFocus) => void;
  readonly anchorItem: StudioItem | null;
  readonly boundary: BoundaryFilter;
  readonly onBoundaryChange: (boundary: BoundaryFilter) => void;
  readonly distance: DistanceFilter;
  readonly multiHopAvailable: boolean;
  readonly onDistanceChange: (distance: DistanceFilter) => void;
  readonly supportsDepth: boolean;
  readonly depth?: ScopeDepth;
  readonly onDepthChange?: (depth: ScopeDepth) => void;
  readonly hideTests?: boolean;
  readonly onHideTestsChange?: (hideTests: boolean) => void;
  readonly edges: readonly MapEdge[];
  readonly result: FilterCompositionResult;
  readonly hasActiveOverrides: boolean;
  readonly onReset: () => void;
  readonly multiKindDiagramNote?: boolean;
}

export function FilterControls({
  artifact,
  availableKinds,
  selectedKinds,
  onToggleKind,
  direction,
  onDirectionChange,
  anchorItem,
  boundary,
  onBoundaryChange,
  distance,
  multiHopAvailable,
  onDistanceChange,
  supportsDepth,
  depth,
  onDepthChange,
  hideTests,
  onHideTestsChange,
  edges,
  result,
  hasActiveOverrides,
  onReset,
  multiKindDiagramNote = false,
}: FilterControlsProps) {
  const kindCounts = new Map<EvidenceKindToggle, number>();
  let internalCount = 0;
  let crossingCount = 0;
  for (const edge of edges) {
    const kind = edgeEvidenceKind(edge.kind);
    if (kind) kindCounts.set(kind, (kindCounts.get(kind) ?? 0) + 1);
    if (edge.scope_class === "internal") internalCount++;
    else if (edge.scope_class === "boundary" || edge.scope_class === "external") crossingCount++;
  }
  const hasAnchor = anchorItem !== null;
  const codeScopeLabel = artifact === "discovery"
    ? (hideTests === true ? "Production only" : hideTests === false ? "Production + tests" : "Test filter in header")
    : "Contract scope";

  return <section className="ak-filter-bar" aria-label="Relationship and scope filters">
    <div className="ak-filter-group" role="group" aria-label="Direction filter">
      <span className="ak-filter-label">Direction</span>
      {DIRECTION_OPTIONS.map(option => {
        const disabled = option.id !== "all" && !hasAnchor;
        return <button
          key={option.id}
          type="button"
          className="ak-filter-btn"
          data-filter-direction={option.id}
          disabled={disabled}
          aria-pressed={direction === option.id}
          title={disabled ? "Select an item to filter incoming or outgoing relationships" : undefined}
          onClick={() => onDirectionChange(option.id)}>
          {option.label}
        </button>;
      })}
      {!hasAnchor && <small className="ak-filter-hint">Select an item for In/Out</small>}
    </div>

    {availableKinds.length > 0 && <div className="ak-filter-group" role="group" aria-label="Relationship kind filter">
      <span className="ak-filter-label">Kind</span>
      {availableKinds.map(kind => {
        const meta = KIND_LABELS[kind];
        const count = kindCounts.get(kind) ?? 0;
        const active = selectedKinds.has(kind);
        return <button
          key={kind}
          type="button"
          className="ak-filter-btn"
          data-filter-kind={kind}
          aria-pressed={active}
          title={meta.title}
          onClick={() => onToggleKind(kind)}>
          {meta.label} <span className="ak-filter-count">{count.toLocaleString()}</span>
        </button>;
      })}
    </div>}

    <div className="ak-filter-group" role="group" aria-label="Boundary filter">
      <span className="ak-filter-label">Boundary</span>
      <button type="button" className="ak-filter-btn" data-filter-boundary="all"
        aria-pressed={boundary === "all"} onClick={() => onBoundaryChange("all")}>
        All <span className="ak-filter-count">{edges.length.toLocaleString()}</span>
      </button>
      <button type="button" className="ak-filter-btn" data-filter-boundary="internal"
        aria-pressed={boundary === "internal"} onClick={() => onBoundaryChange("internal")}>
        Internal <span className="ak-filter-count">{internalCount.toLocaleString()}</span>
      </button>
      <button type="button" className="ak-filter-btn" data-filter-boundary="crossing"
        aria-pressed={boundary === "crossing"} onClick={() => onBoundaryChange("crossing")}>
        Crossing / External <span className="ak-filter-count">{crossingCount.toLocaleString()}</span>
      </button>
    </div>

    <div className="ak-filter-group" role="group" aria-label="Relationship distance">
      <span className="ak-filter-label">Distance</span>
      <button type="button" className="ak-filter-btn" data-filter-distance="direct"
        aria-pressed={distance === "direct"} onClick={() => onDistanceChange("direct")}>
        Direct (1-hop)
      </button>
      <button
        type="button"
        className="ak-filter-btn"
        data-filter-distance="multi_hop"
        data-availability={multiHopAvailable ? "measured" : "unavailable"}
        disabled={!multiHopAvailable}
        aria-pressed={multiHopAvailable && distance === "multi_hop"}
        title={multiHopAvailable
          ? "Include multi-hop relationships published in this snapshot"
          : "Additional hops unavailable: this snapshot publishes direct 1-hop relationships only."}
        onClick={() => multiHopAvailable && onDistanceChange("multi_hop")}>
        Additional hops{!multiHopAvailable && " (Unavailable)"}
      </button>
    </div>

    {supportsDepth && depth && <div className="ak-filter-group" role="group" aria-label="File scope">
      <span className="ak-filter-label">File scope</span>
      {onDepthChange ? <>
        <button type="button" className="ak-filter-btn" data-filter-depth="direct"
          aria-pressed={depth === "direct"} onClick={() => onDepthChange("direct")}>
          Direct ownership
        </button>
        <button type="button" className="ak-filter-btn" data-filter-depth="descendants"
          aria-pressed={depth === "descendants"} onClick={() => onDepthChange("descendants")}>
          Descendants
        </button>
      </> : <span className="ak-filter-pill" data-filter-depth={depth}>
        {depth === "descendants" ? "Descendants" : "Direct ownership"}
      </span>}
    </div>}

    {onHideTestsChange !== undefined ? <div className="ak-filter-group" role="group" aria-label="Code scope">
      <span className="ak-filter-label">Code scope</span>
      <button type="button" className="ak-filter-btn" data-filter-code="production"
        aria-pressed={hideTests === true} onClick={() => onHideTestsChange(true)}>
        Production
      </button>
      <button type="button" className="ak-filter-btn" data-filter-code="all"
        aria-pressed={hideTests !== true} onClick={() => onHideTestsChange(false)}>
        Production + Tests
      </button>
    </div> : <span className="ak-filter-pill" data-code-scope-note={artifact}>
      Code: {codeScopeLabel}
    </span>}

    <div className="ak-filter-status" role="status" aria-live="polite">
      {result.hiddenTotal > 0 && <span className="ak-filter-badge" data-state="filtered">
        Filtered · {result.hiddenTotal.toLocaleString()} hidden
      </span>}
      {multiKindDiagramNote && <small className="ak-filter-hint">
        Diagram draws one facet; List composes all selected kinds
      </small>}
      {hasActiveOverrides && <button type="button" className="ak-filter-reset" onClick={onReset}>
        Reset filters
      </button>}
    </div>
  </section>;
}

export function EmptyStateNotice({
  diagnosis,
  onAction,
}: {
  readonly diagnosis: EmptyStateDiagnosis;
  readonly onAction: (action: EmptyStateAction) => void;
}) {
  return <section
    className="ak-empty-notice"
    role="status"
    aria-live="polite"
    data-empty-reason={diagnosis.reason}>
    <div className="ak-empty-notice-head">
      <span className="ak-empty-tag" data-reason={diagnosis.reason}>
        {REASON_TAGS[diagnosis.reason]}
      </span>
      <strong>{diagnosis.title}</strong>
    </div>
    <p>{diagnosis.detail}</p>
    {diagnosis.actions.length > 0 && <div className="ak-empty-actions">
      {diagnosis.actions.map(action => <button
        key={`${action.kind}:${action.label}`}
        type="button"
        className="ak-empty-action"
        data-empty-action={action.kind}
        onClick={() => onAction(action)}>
        {action.label}
      </button>)}
    </div>}
  </section>;
}
