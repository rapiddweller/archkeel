import type { FacetId, NeighborFocus } from "../workspace/contracts.js";
import { facets } from "../workspace/workspace-state.js";
import type { MapEdge, MapResponse, RelationKind, StudioItem } from "../model/studio-model.js";
import { isWithin, pageItems } from "./layout.js";
import { withinCardRelations } from "./relations.js";

export type ContainmentPage = Pick<MapResponse, "parent" | "groups" | "items" | "stubs">;

export type BoundaryFilter = "all" | "internal" | "crossing";
export type DistanceFilter = "direct" | "multi_hop";
export type EvidenceKindToggle = "imports" | "calls" | "declared" | "interfaces";

export interface RelationshipFilterState {
  readonly direction: NeighborFocus;
  readonly kinds: ReadonlySet<EvidenceKindToggle>;
  readonly baselineKinds?: ReadonlySet<EvidenceKindToggle>;
  readonly distance: DistanceFilter;
  readonly boundary: BoundaryFilter;
}

export interface FilterCompositionResult {
  readonly visible: readonly MapEdge[];
  readonly totalInScope: number;
  readonly hiddenByKind: number;
  readonly hiddenByBoundary: number;
  readonly hiddenByDirection: number;
  readonly hiddenTotal: number;
  readonly activeFilters: readonly string[];
}

export type EmptyStateReason =
  | "zero_observed"
  | "filtered_out"
  | "excluded_tests"
  | "unresolved_evidence"
  | "unavailable_analysis"
  | "external_only"
  | "unloaded_results"
  | "missing_endpoint"
  | "within_card_only";

export type ContinuationKind =
  | "reset_filters"
  | "include_tests"
  | "show_external"
  | "open_parent"
  | "load_remaining"
  | "inspect_evidence";

export interface EmptyStateAction {
  readonly kind: ContinuationKind;
  readonly label: string;
  readonly target?: StudioItem;
  readonly edge?: MapEdge;
}

export interface EmptyStateDiagnosis {
  readonly reason: EmptyStateReason;
  readonly title: string;
  readonly detail: string;
  readonly hiddenCount?: number;
  readonly actions: readonly EmptyStateAction[];
}

export interface EmptyStateInput {
  readonly facet: FacetId;
  readonly response: Pick<
    MapResponse,
    "parent" | "items" | "edges" | "scope_chain" | "scope_complete" | "coverage"
  > & Partial<Pick<MapResponse, "scope_truncated" | "next_cursor" | "scope_counts">>;
  readonly hasScan: boolean;
  readonly hideTests?: boolean;
  readonly hiddenByFilters?: number;
  readonly activeFilterLabels?: readonly string[];
  readonly boundaryFilter?: BoundaryFilter;
  readonly missingEndpointCount?: number;
  readonly canLoadMore?: boolean;
  readonly mode?: "relations" | "items";
}

export function edgeEvidenceKind(kind: RelationKind): EvidenceKindToggle | null {
  switch (kind) {
    case "import":
    case "import_site":
      return "imports";
    case "call":
    case "source_call":
      return "calls";
    case "requires":
      return "declared";
    case "interface":
      return "interfaces";
    default:
      return null;
  }
}

export function relationKindsForToggles(toggles: ReadonlySet<EvidenceKindToggle>): Set<RelationKind> {
  const result = new Set<RelationKind>();
  for (const toggle of toggles) {
    for (const kind of facets.find(({ id }) => id === toggle)?.kinds ?? []) {
      result.add(kind);
    }
  }
  return result;
}

export function availableEvidenceKinds(
  edges: readonly MapEdge[],
  hasScan: boolean,
  observedOnly: boolean,
): EvidenceKindToggle[] {
  const present = new Set<EvidenceKindToggle>();
  for (const edge of edges) {
    const toggle = edgeEvidenceKind(edge.kind);
    if (!toggle) continue;
    if (!hasScan && (toggle === "imports" || toggle === "calls")) continue;
    if (observedOnly && (toggle === "declared" || toggle === "interfaces")) continue;
    present.add(toggle);
  }
  const order: readonly EvidenceKindToggle[] = ["imports", "calls", "declared", "interfaces"];
  return order.filter(kind => present.has(kind));
}

export function hasMultiHopEvidence(response: Pick<MapResponse, "edges">): boolean {
  // The map API currently publishes direct 1-hop relationships only; never synthesize multi-hop data.
  return response.edges.some(edge => {
    const candidate = edge as { hops?: unknown; distance?: unknown };
    return (typeof candidate.hops === "number" && candidate.hops > 1) ||
      (typeof candidate.distance === "number" && candidate.distance > 1);
  });
}

export function applyRelationshipFilters(
  edges: readonly MapEdge[],
  filters: RelationshipFilterState,
  anchorId: string | null,
  page?: ContainmentPage,
): FilterCompositionResult {
  const baseline = filters.baselineKinds;
  const containment = page && anchorId !== null
    ? { entries: pageItems(page), groups: new Set(page.groups.map(group => group.id)) }
    : null;
  // Match layout.ts focusMap group containment so selecting a parent group retains descendant links.
  const withinAnchor = (endpointId: string | null): boolean => {
    if (endpointId === null || anchorId === null) return false;
    if (endpointId === anchorId) return true;
    return containment !== null && isWithin(containment.entries, containment.groups, endpointId, anchorId);
  };
  let totalInScope = 0;
  let hiddenByKind = 0;
  let hiddenByBoundary = 0;
  let hiddenByDirection = 0;
  const visible: MapEdge[] = [];
  for (const edge of edges) {
    const toggle = edgeEvidenceKind(edge.kind);
    if (!toggle) continue;
    const selected = filters.kinds.has(toggle);
    const inBaseline = baseline === undefined || baseline.has(toggle);
    if (!selected && !inBaseline) continue;
    totalInScope++;
    if (!selected) {
      hiddenByKind++;
      continue;
    }
    if (filters.boundary === "internal" && edge.scope_class !== "internal") {
      hiddenByBoundary++;
      continue;
    }
    if (filters.boundary === "crossing" && edge.scope_class !== "boundary" && edge.scope_class !== "external") {
      hiddenByBoundary++;
      continue;
    }
    if (filters.direction !== "all" && anchorId !== null) {
      const inbound = withinAnchor(edge.target);
      const outbound = withinAnchor(edge.source);
      const matches = filters.direction === "in" ? inbound
        : filters.direction === "out" ? outbound
        : inbound || outbound;
      if (!matches) {
        hiddenByDirection++;
        continue;
      }
    }
    visible.push(edge);
  }
  const activeFilters: string[] = [];
  if (hiddenByKind > 0) activeFilters.push("Relationship kind");
  if (filters.boundary === "internal") activeFilters.push("Boundary: Internal only");
  else if (filters.boundary === "crossing") activeFilters.push("Boundary: Crossing & external");
  if (filters.direction !== "all" && anchorId !== null) {
    const label = filters.direction === "in" ? "Incoming" : filters.direction === "out" ? "Outgoing" : "Both";
    activeFilters.push(`Direction: ${label}`);
  }
  const hiddenTotal = hiddenByKind + hiddenByBoundary + hiddenByDirection;
  return { visible, totalInScope, hiddenByKind, hiddenByBoundary, hiddenByDirection, hiddenTotal, activeFilters };
}

/**
 * Return whether invoking `discovery.load()` will actually initiate a pending inventory load.
 * Prevents advertising a permanent no-op "Load remaining" button once inventory is loaded or in flight.
 */
export function canLoadMoreDiscovery(
  discovery: { readonly inventory: MapResponse | null; readonly loading?: boolean } | null | undefined,
): boolean {
  return Boolean(discovery && !discovery.inventory && !discovery.loading);
}

export function diagnoseEmptyState(input: EmptyStateInput): EmptyStateDiagnosis {
  const { facet, response, hasScan, hideTests, boundaryFilter, mode = "relations" } = input;
  const ownerTarget = response.scope_chain.at(-1);
  const parentTarget = response.parent !== "system"
    ? response.scope_chain.at(-2) ?? { id: "system", name: "System", kind: "system" }
    : undefined;
  const parentLabel = parentTarget ? (parentTarget.display_name ?? parentTarget.name) : "System";
  const parentAction: EmptyStateAction | null = parentTarget
    ? { kind: "open_parent", label: `Open ${parentLabel}`, target: parentTarget }
    : null;
  const hiddenByFilters = input.hiddenByFilters ?? 0;
  const kinds = facets.find(({ id }) => id === facet)?.kinds ?? [];
  const facetEdges = kinds.length > 0 ? response.edges.filter(edge => kinds.includes(edge.kind)) : response.edges;
  const withinCard = mode === "relations" ? withinCardRelations(response.edges, facet) : { edges: [], sites: 0 };
  const pageTruncated = !response.scope_complete || response.scope_truncated === true ||
    response.coverage?.truncated === true || response.next_cursor != null;
  // Require explicit call_coverage_partial === false before proving 0 observed calls (Q20/Q21).
  const coverageIncomplete = response.coverage == null || response.coverage.complete !== true ||
    (facet === "calls" && response.coverage.call_coverage_partial !== false);

  if ((facet === "imports" || facet === "calls") && !hasScan) {
    return {
      reason: "unavailable_analysis",
      title: "Source scan unavailable",
      detail: "Source scan analysis is required for observed imports and calls.",
      actions: parentAction ? [parentAction] : [],
    };
  }
  if ((facet === "declared" || facet === "interfaces") && response.coverage?.observed_only === true) {
    return {
      reason: "unavailable_analysis",
      title: "Contract analysis unavailable",
      detail: "This discovery snapshot has no declared contract relationships.",
      actions: parentAction ? [parentAction] : [],
    };
  }
  if (hiddenByFilters > 0) {
    const filterList = input.activeFilterLabels?.length ? `: ${input.activeFilterLabels.join(", ")}` : "";
    const unit = mode === "items" ? "item" : "relationship";
    const actions: EmptyStateAction[] = [{ kind: "reset_filters", label: "Reset filters" }];
    if (boundaryFilter === "internal") {
      actions.push({ kind: "show_external", label: "Show crossing & external" });
    }
    return {
      reason: "filtered_out",
      title: "Hidden by active filters",
      detail: `${hiddenByFilters.toLocaleString()} ${unit}${hiddenByFilters === 1 ? "" : "s"} hidden by active filters${filterList}.`,
      hiddenCount: hiddenByFilters,
      actions,
    };
  }
  if (pageTruncated || coverageIncomplete) {
    const actions: EmptyStateAction[] = [];
    if (input.canLoadMore) actions.push({ kind: "load_remaining", label: "Load remaining" });
    if (withinCard.sites > 0 && (withinCard.edges[0] || ownerTarget)) {
      actions.push({
        kind: "inspect_evidence",
        label: "Inspect within-card evidence",
        edge: withinCard.edges[0],
        target: ownerTarget,
      });
    }
    if (hideTests === true) actions.push({ kind: "include_tests", label: "Include tests" });
    if (parentAction) actions.push(parentAction);
    const baseDetail = pageTruncated
      ? "This scope response is incomplete or truncated; additional records are not loaded."
      : "Snapshot coverage is incomplete or unknown; absence of records in this scope cannot be proven.";
    const withinNote = withinCard.sites > 0
      ? ` ${withinCard.sites.toLocaleString()} ${withinCard.sites === 1 ? "site" : "sites"} recorded within one card.`
      : "";
    return {
      reason: "unloaded_results",
      title: "Unloaded or truncated results",
      detail: `${baseDetail}${withinNote}`,
      actions,
    };
  }
  const missingEndpoints = input.missingEndpointCount ?? 0;
  if (missingEndpoints > 0) {
    const missingEdge = facetEdges.find(edge => edge.drawn === true);
    return {
      reason: "missing_endpoint",
      title: "Missing diagram endpoint",
      detail: `${missingEndpoints.toLocaleString()} relationship${missingEndpoints === 1 ? "" : "s"} cannot be drawn because an endpoint is outside this page.`,
      actions: [
        ...(parentAction ? [parentAction] : []),
        ...(missingEdge || ownerTarget
          ? [{ kind: "inspect_evidence" as const, label: "Inspect undrawn evidence", edge: missingEdge, target: ownerTarget }]
          : []),
      ],
    };
  }
  const crossingEdges = facetEdges.filter(edge => edge.scope_class === "external" || edge.scope_class === "boundary");
  const crossingCount = crossingEdges.reduce((sum, edge) => sum + (edge.count ?? 1), 0) ||
    (mode === "relations" && kinds.length === 0 && response.scope_counts
      ? response.scope_counts.external.underlying + response.scope_counts.boundary.underlying : 0);
  if (mode === "relations" && crossingCount > 0) {
    const actions: EmptyStateAction[] = [];
    if (boundaryFilter === "internal") actions.push({ kind: "show_external", label: "Show external" });
    if (parentAction) actions.push(parentAction);
    if (crossingEdges[0] || ownerTarget) {
      actions.push({ kind: "inspect_evidence", label: "Inspect undrawn evidence", edge: crossingEdges[0], target: ownerTarget });
    }
    return {
      reason: "external_only",
      title: "External or boundary targets only",
      detail: `${crossingCount.toLocaleString()} external or boundary relationship${crossingCount === 1 ? "" : "s"} reach outside this scope.`,
      actions,
    };
  }
  const unresolvedEdges = facetEdges.filter(edge =>
    edge.target === null || edge.scope_class === "untargeted" ||
    edge.resolution === "unresolved" || edge.resolution === "unknown");
  const unresolvedCount = unresolvedEdges.reduce((sum, edge) => sum + (edge.count ?? 1), 0) ||
    (mode === "relations" && kinds.length === 0 && response.scope_counts ? response.scope_counts.untargeted.underlying : 0);
  if (mode === "relations" && unresolvedCount > 0) {
    return {
      reason: "unresolved_evidence",
      title: "Unresolved evidence only",
      detail: `${unresolvedCount.toLocaleString()} recorded site${unresolvedCount === 1 ? "" : "s"} lack a resolved target definition in this scope.`,
      actions: [
        ...(unresolvedEdges[0] || ownerTarget
          ? [{ kind: "inspect_evidence" as const, label: "Inspect unresolved evidence", edge: unresolvedEdges[0], target: ownerTarget }]
          : []),
        ...(parentAction ? [parentAction] : []),
      ],
    };
  }
  if (mode === "relations" && withinCard.sites > 0) {
    const facetLabel = facets.find(({ id }) => id === facet)?.label.toLowerCase() ?? facet;
    const siteWord = withinCard.sites === 1 ? "site" : "sites";
    const actions: EmptyStateAction[] = [];
    if (withinCard.edges[0] || ownerTarget) {
      actions.push({
        kind: "inspect_evidence",
        label: "Inspect within-card evidence",
        edge: withinCard.edges[0],
        target: ownerTarget,
      });
    }
    if (hideTests === true) actions.push({ kind: "include_tests", label: "Include tests" });
    if (parentAction) actions.push(parentAction);
    return {
      reason: "within_card_only",
      title: `No ${facetLabel} drawn between cards`,
      detail: `${withinCard.sites.toLocaleString()} ${siteWord} within one card; open a card or inspect evidence to view them.`,
      actions,
    };
  }
  if (hideTests === true) {
    return {
      reason: "excluded_tests",
      title: "Tests excluded by code scope",
      detail: "Production-only filtering is active; test files and test-only relationships are currently excluded.",
      actions: [
        { kind: "include_tests", label: "Include tests" },
        ...(parentAction ? [parentAction] : []),
      ],
    };
  }
  const facetLabel = facets.find(({ id }) => id === facet)?.label.toLowerCase() ?? facet;
  return {
    reason: "zero_observed",
    title: mode === "items" ? "No items in scope" : "Zero observed relationships",
    detail: mode === "items"
      ? "This complete snapshot publishes zero items in this scope."
      : `Zero ${facetLabel} relationships were observed between items in this scope.`,
    actions: parentAction ? [parentAction] : [],
  };
}
