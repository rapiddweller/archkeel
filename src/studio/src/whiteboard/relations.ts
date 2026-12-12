import type { EdgeBundle, FacetId, RelationshipContext } from "../workspace/contracts.js";
import { facets } from "../workspace/workspace-state.js";
import type { MapEdge, MapResponse, StudioItem } from "../model/studio-model.js";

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

function ownerComponentId(id: string, entries: ReadonlyMap<string, StudioItem>): string | null {
  const seen = new Set<string>();
  let current = entries.get(id);
  while (current && !seen.has(current.id)) {
    if (current.kind === "component" || current.kind === "part") return current.id;
    seen.add(current.id);
    current = current.parent ? entries.get(current.parent) : undefined;
  }
  return id.startsWith("component:") || id.startsWith("part:") ? id : null;
}

function componentKey(item: StudioItem): string {
  if (item.id.startsWith("component:")) return item.id.slice("component:".length);
  if (item.id.startsWith("part:")) return item.id.slice("part:".length);
  return item.name;
}

export function bundleMatchesContext(
  bundle: EdgeBundle,
  context: RelationshipContext,
  entries: ReadonlyMap<string, StudioItem>,
): boolean {
  if (bundle.source.id === context.sourceId && bundle.target.id === context.targetId) return true;
  if (
    context.sourceComponentId &&
    context.targetComponentId &&
    ownerComponentId(bundle.source.id, entries) === context.sourceComponentId &&
    ownerComponentId(bundle.target.id, entries) === context.targetComponentId
  ) {
    return true;
  }
  return (
    Boolean(context.consumer) &&
    Boolean(context.provider) &&
    componentKey(bundle.source) === context.consumer &&
    componentKey(bundle.target) === context.provider
  );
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
