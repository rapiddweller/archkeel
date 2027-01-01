import type { EdgeBundle, FacetId, NeighborFocus } from "../workspace/contracts.js";
import { facets } from "../workspace/workspace-state.js";
import type { MapEdge, MapResponse, RelationKind, StudioItem } from "../model/studio-model.js";

export type BoundaryFilter = "all" | "internal" | "crossing";
export type DistanceFilter = "direct" | "multi_hop";
export type EvidenceKindToggle = "imports" | "calls" | "declared" | "interfaces";

export interface RelationshipFilterState {
  readonly direction: NeighborFocus;
  readonly kinds: ReadonlySet<EvidenceKindToggle>;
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
  | "missing_endpoint";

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
): FilterCompositionResult {
  let hiddenByKind = 0;
  let hiddenByBoundary = 0;
  let hiddenByDirection = 0;
  const visible: MapEdge[] = [];
  for (const edge of edges) {
    const toggle = edgeEvidenceKind(edge.kind);
    if (!toggle) continue;
    if (!filters.kinds.has(toggle)) {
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
      const inbound = edge.target === anchorId;
      const outbound = edge.source === anchorId;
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
  return { visible, totalInScope: edges.length, hiddenByKind, hiddenByBoundary, hiddenByDirection, hiddenTotal, activeFilters };
}

export function diagnoseEmptyState(input: EmptyStateInput): EmptyStateDiagnosis {
  const { facet, response, hasScan, hideTests, boundaryFilter, mode = "relations" } = input;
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
  const truncated = !response.scope_complete || response.scope_truncated === true ||
    response.coverage?.truncated === true || response.next_cursor != null;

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
  if (truncated) {
    const actions: EmptyStateAction[] = [];
    if (input.canLoadMore) actions.push({ kind: "load_remaining", label: "Load remaining" });
    if (parentAction) actions.push(parentAction);
    return {
      reason: "unloaded_results",
      title: "Unloaded or truncated results",
      detail: "This scope response is incomplete or truncated; additional records are not loaded.",
      actions,
    };
  }
  const missingEndpoints = input.missingEndpointCount ?? 0;
  if (missingEndpoints > 0) {
    return {
      reason: "missing_endpoint",
      title: "Missing diagram endpoint",
      detail: `${missingEndpoints.toLocaleString()} relationship${missingEndpoints === 1 ? "" : "s"} cannot be drawn because an endpoint is outside this page.`,
      actions: [
        ...(parentAction ? [parentAction] : []),
        { kind: "inspect_evidence", label: "Inspect undrawn evidence" },
      ],
    };
  }
  const crossingEdges = facetEdges.filter(edge => edge.scope_class === "external" || edge.scope_class === "boundary");
  const crossingCount = crossingEdges.reduce((sum, edge) => sum + (edge.count ?? 1), 0) ||
    (mode === "relations" && response.scope_counts
      ? response.scope_counts.external.underlying + response.scope_counts.boundary.underlying : 0);
  if (mode === "relations" && crossingCount > 0) {
    const actions: EmptyStateAction[] = [];
    if (boundaryFilter === "internal") actions.push({ kind: "show_external", label: "Show external" });
    if (parentAction) actions.push(parentAction);
    actions.push({ kind: "inspect_evidence", label: "Inspect undrawn evidence" });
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
    (mode === "relations" && response.scope_counts ? response.scope_counts.untargeted.underlying : 0);
  if (mode === "relations" && unresolvedCount > 0) {
    return {
      reason: "unresolved_evidence",
      title: "Unresolved evidence only",
      detail: `${unresolvedCount.toLocaleString()} recorded site${unresolvedCount === 1 ? "" : "s"} lack a resolved target definition in this scope.`,
      actions: [
        { kind: "inspect_evidence", label: "Inspect unresolved evidence" },
        ...(parentAction ? [parentAction] : []),
      ],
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

interface EmptyFacetInfo {
  reason: "no local edges" | "grants cross this boundary" | "inter-part view" | "evidence missing or truncated";
  detail: string;
  actionTarget?: StudioItem;
  actionLabel?: string;
}

export function emptyFacetInfo(
  facet: FacetId,
  response: Pick<MapResponse, "parent" | "items" | "edges" | "scope_chain" | "scope_complete" | "coverage">,
  hasScan: boolean,
  untargetedSites: number,
  notDrawnPublisher: number,
): EmptyFacetInfo | null {
  if (facet === "structure") return null;
  const kinds = facets.find(({ id }) => id === facet)?.kinds ?? [];
  const hasComponents = response.items.some(item => item.kind === "component" || item.kind === "part");
  const boundaryEdges = response.edges.filter(edge => kinds.includes(edge.kind) && edge.scope_class === "boundary");
  const boundaryFacetCount = boundaryEdges.length;
  const boundaryTotal = boundaryEdges.reduce((total, edge) => total + (edge.count ?? 1), 0);
  const truncatedScope = !response.scope_complete || response.coverage?.truncated === true;
  const parentTarget = response.parent !== "system"
    ? response.scope_chain.at(-2) ?? { id: "system", name: "System", kind: "system" }
    : undefined;
  const parentLabel = parentTarget ? (parentTarget.display_name ?? parentTarget.name) : "System";

  if (truncatedScope && facet !== "calls") {
    return { reason: "evidence missing or truncated", detail: "this scope response is truncated" };
  }
  if ((facet === "calls" || facet === "imports") && !hasScan) {
    return { reason: "evidence missing or truncated", detail: "source scan evidence is required for this facet" };
  }
  if (facet === "declared" || facet === "interfaces") {
    if (response.coverage?.observed_only && boundaryTotal === 0) {
      return { reason: "evidence missing or truncated", detail: "this snapshot has no declared target grants" };
    }
    if (boundaryTotal > 0 && parentTarget) {
      return {
        reason: facet === "declared" ? "grants cross this boundary" : "inter-part view",
        detail: facet === "declared"
          ? `${boundaryTotal.toLocaleString()} boundary grant(s) reach outside this scope`
          : `${boundaryTotal.toLocaleString()} boundary interface edge(s) cross this scope`,
        actionTarget: parentTarget,
        actionLabel: `Open ${parentLabel}`,
      };
    }
    if (facet === "interfaces") {
      return {
        reason: "inter-part view",
        detail: !hasComponents && parentTarget
          ? "interfaces connect components or parts across boundaries"
          : "no inter-part interface relationships published in this scope",
        actionTarget: !hasComponents ? parentTarget : undefined,
        actionLabel: !hasComponents && parentTarget ? `Open ${parentLabel}` : undefined,
      };
    }
    if (!hasComponents && parentTarget) {
      return {
        reason: "grants cross this boundary",
        detail: "component-level grants live on a parent container or System",
        actionTarget: parentTarget,
        actionLabel: `Open ${parentLabel}`,
      };
    }
    return { reason: "no local edges", detail: "none declared between visible components in this scope" };
  }
  if (facet === "calls") {
    const withinCard = response.edges.filter(edge => kinds.includes(edge.kind) && edge.source === edge.target && !edge.drawn)
      .reduce((total, edge) => total + (edge.count ?? 1), 0);
    return {
      reason: (untargetedSites > 0 || truncatedScope) ? "evidence missing or truncated" : "no local edges",
      detail: `no calls drawn between cards · ${withinCard.toLocaleString()} sites within one card`,
      actionTarget: boundaryFacetCount > 0 ? parentTarget : undefined,
      actionLabel: boundaryFacetCount > 0 && parentTarget ? `Open ${parentLabel}` : undefined,
    };
  }
  if (boundaryFacetCount > 0 && parentTarget) {
    return {
      reason: "no local edges",
      detail: `${boundaryFacetCount.toLocaleString()} edge(s) cross this boundary (${notDrawnPublisher.toLocaleString()} undrawn)`,
      actionTarget: parentTarget,
      actionLabel: `Open ${parentLabel}`,
    };
  }
  return { reason: "no local edges", detail: "none recorded between visible items in this scope" };
}

type DrawnRelation = MapEdge & { target: string };

function hasTarget(edge: MapEdge): edge is DrawnRelation {
  return edge.target !== null;
}

export function selectRelations(edges: readonly MapEdge[], facet: FacetId, ids: ReadonlySet<string>) {
  const kinds = facets.find(({ id }) => id === facet)?.kinds ?? [];
  const drawn: DrawnRelation[] = [];
  const notDrawn = { otherFacet: 0, publisher: 0, missingEndpoint: 0 };
  const undrawnReasons = new Map<string, number>();
  for (const edge of edges) {
    if (!kinds.includes(edge.kind)) notDrawn.otherFacet++;
    else if (edge.drawn !== true) {
      notDrawn.publisher++;
      const { scope_class, reason, resolution } = edge;
      const label = edge.kind === "call" && edge.target === null && resolution === "resolved" && reason == null
        ? "No linked target definition"
        : [scope_class, reason ?? resolution].filter(Boolean).join(" · ");
      undrawnReasons.set(label, (undrawnReasons.get(label) ?? 0) + 1);
    } else if (!hasTarget(edge) || !ids.has(edge.source) || !ids.has(edge.target)) notDrawn.missingEndpoint++;
    else drawn.push(edge);
  }
  return { drawn, notDrawn, undrawnReasons };
}

function bundleKey({ source, target, kind, origin }: Omit<EdgeBundle, "relations">) {
  return JSON.stringify([source.id, target.id, kind, origin]);
}

export function bundleId(bundle: EdgeBundle) {
  return bundle.relations.length === 1 ? bundle.relations[0].id : `bundle:${bundleKey(bundle)}`;
}

export function bundleRelations(
  entries: ReadonlyMap<string, StudioItem>,
  page: Pick<MapResponse, "parent" | "items" | "groups" | "stubs">,
  edges: readonly DrawnRelation[],
  collapsed: ReadonlySet<string>,
) {
  const inside = new Set([...page.items, ...page.groups].map(item => item.id));
  const endpoints = new Map(entries);
  const outside = new Map<string, StudioItem>();
  for (const stub of page.stubs) {
    const owner = stub.context?.filter(item =>
      item.kind === "layer" || item.kind === "directory" || item.kind === "file_group").at(-1);
    const groupOutside = collapsed.size > 0 || owner?.kind !== "layer" || stub.kind !== "component";
    const published = groupOutside && owner && owner.id !== page.parent && !inside.has(owner.id) ? owner : stub;
    const endpoint = outside.get(published.id) ?? published;
    endpoints.set(stub.id, endpoint);
    outside.set(endpoint.id, endpoint);
  }
  for (const item of page.items) {
    const groupId = item.layer_group ?? item.parent;
    if (!groupId || !collapsed.has(groupId)) continue;
    const group = entries.get(groupId);
    if (group) endpoints.set(item.id, group);
  }
  const bundles = new Map<string, EdgeBundle & { relations: MapEdge[] }>();
  for (const edge of edges) {
    const source = endpoints.get(edge.source);
    const target = endpoints.get(edge.target);
    if (!source || !target) continue;
    // A module import and its import sites can describe the same directed link.
    // Keep both records in the bundle without adding their overlapping counts.
    const localImport = edge.origin === "observed_static" && edge.scope_class === "internal" &&
      source.id === edge.source && target.id === edge.target &&
      (edge.kind === "import" || edge.kind === "import_site");
    const ends = { source, target, kind: localImport ? "imports" : edge.kind, origin: edge.origin };
    const key = bundleKey(ends);
    const bundle = bundles.get(key);
    if (bundle) bundle.relations.push(edge);
    else bundles.set(key, { ...ends, relations: [edge] });
  }
  const lines: EdgeBundle[] = [];
  const internal = new Map<string, EdgeBundle[]>();
  for (const bundle of bundles.values()) {
    const id = bundle.source.id;
    if (id === bundle.target.id && (collapsed.has(id) || outside.has(id))) {
      const previous = internal.get(id) ?? [];
      previous.push(bundle);
      internal.set(id, previous);
    } else {
      lines.push(bundle);
    }
  }
  const referenced = new Set(lines.flatMap(({ source, target }) => [source.id, target.id]));
  for (const id of internal.keys()) referenced.add(id);
  const stubs = [...outside.values()].filter(item => referenced.has(item.id));
  return { lines, internal, stubs };
}

export function relationSummary({ internal, boundary, external, untargeted }: MapResponse["scope_counts"]) {
  return {
    outside: boundary.underlying + external.underlying + untargeted.underlying,
    publisherNotDrawn: internal.not_drawn + boundary.not_drawn + external.not_drawn + untargeted.not_drawn,
  };
}
