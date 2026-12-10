import type { EdgeBundle, FacetId, RelationshipContext } from "../workspace/contracts.js";
import { facets } from "../workspace/workspace-state.js";
import type { MapEdge, MapResponse, StudioItem } from "../model/studio-model.js";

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
      const label = [scope_class, reason ?? resolution].filter(Boolean).join(" · ");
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
    const published = owner && owner.id !== page.parent && !inside.has(owner.id) ? owner : stub;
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
    const ends = { source, target, kind: edge.kind, origin: edge.origin };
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
