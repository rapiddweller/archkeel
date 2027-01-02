import type { EdgeBundle, FacetId } from "../workspace/contracts.js";
import { facets } from "../workspace/workspace-state.js";
import type { MapEdge, MapResponse, StudioItem } from "../model/studio-model.js";

interface EmptyFacetInfo {
  reason: "no local edges" | "grants cross this boundary" | "inter-part view" | "evidence missing or truncated";
  detail: string;
  actionTarget?: StudioItem;
  actionLabel?: string;
}

export function withinCardRelations(
  edges: readonly MapEdge[],
  facet: FacetId,
): { readonly edges: readonly MapEdge[]; readonly sites: number } {
  const kinds = facets.find(({ id }) => id === facet)?.kinds ?? [];
  const matched = edges.filter(edge =>
    (kinds.length === 0 || kinds.includes(edge.kind)) &&
    edge.source === edge.target &&
    !edge.drawn);
  const sites = matched.reduce((total, edge) => total + (edge.count ?? 1), 0);
  return { edges: matched, sites };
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
    const { sites: withinCard } = withinCardRelations(response.edges, facet);
    return {
      reason: (untargetedSites > 0 || truncatedScope) ? "evidence missing or truncated" : "no local edges",
      detail: `no calls drawn between cards · ${withinCard.toLocaleString()} ${withinCard === 1 ? "site" : "sites"} within one card`,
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
  const { sites: withinCard } = withinCardRelations(response.edges, facet);
  if (withinCard > 0) {
    return {
      reason: "no local edges",
      detail: `no ${facet} drawn between cards · ${withinCard.toLocaleString()} ${withinCard === 1 ? "site" : "sites"} within one card`,
      actionTarget: boundaryFacetCount > 0 ? parentTarget : undefined,
      actionLabel: boundaryFacetCount > 0 && parentTarget ? `Open ${parentLabel}` : undefined,
    };
  }
  return { reason: "no local edges", detail: "none recorded between visible items in this scope" };
}

type DrawnRelation = MapEdge & { target: string };

function hasTarget(edge: MapEdge): edge is DrawnRelation {
  return edge.target !== null;
}

/**
 * Return the drawable endpoint IDs for `selectRelations` on a map page.
 * Matches `MapDiagram`: on the `declared` facet, include the scope owner from `scope_chain`
 * when a drawn `requires` relationship connects the owner to items in this scope.
 */
export function drawableEndpointIds(
  scope: Pick<MapResponse, "parent" | "items" | "groups" | "stubs" | "scope_chain">,
  edges: readonly MapEdge[],
  facet: FacetId,
): Set<string> {
  const ids = new Set([...scope.items, ...scope.groups, ...scope.stubs].map(item => item.id));
  if (facet === "declared") {
    const owner = scope.scope_chain.find(item => item.id === scope.parent);
    if (
      owner &&
      edges.some(edge => edge.drawn === true && edge.kind === "requires" &&
        (edge.source === owner.id || edge.target === owner.id))
    ) {
      ids.add(owner.id);
    }
  }
  return ids;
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
  if (collapsed.size > 0) {
    // Remap every hidden descendant (items and nested groups) to its outermost collapsed group
    // so ELK never sees edges referencing nodes filtered out by filterCollapsedPage.
    const groupIds = new Set(page.groups.map(group => group.id));
    for (const item of [...page.items, ...page.groups]) {
      let current = item.layer_group ?? item.parent;
      let ancestor: StudioItem | undefined;
      const seen = new Set<string>([item.id]);
      while (current && groupIds.has(current) && !seen.has(current)) {
        seen.add(current);
        const parentItem = entries.get(current);
        if (collapsed.has(current) && parentItem) ancestor = parentItem;
        current = parentItem?.layer_group ?? parentItem?.parent;
      }
      if (ancestor) endpoints.set(item.id, ancestor);
    }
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
  const stubEndpoints = new Map<string, string>();
  for (const stub of page.stubs) {
    const endpoint = endpoints.get(stub.id);
    if (endpoint && endpoint.id !== stub.id && referenced.has(endpoint.id)) {
      stubEndpoints.set(stub.id, endpoint.id);
    }
  }
  return { lines, internal, stubs, stubEndpoints };
}

export function relationSummary({ internal, boundary, external, untargeted }: MapResponse["scope_counts"]) {
  return {
    outside: boundary.underlying + external.underlying + untargeted.underlying,
    publisherNotDrawn: internal.not_drawn + boundary.not_drawn + external.not_drawn + untargeted.not_drawn,
  };
}
