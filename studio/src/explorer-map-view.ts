import type { ArtifactKind, MapResponse, RelationOrigin, ScopeClass, StudioEdge, StudioItem } from "./studio-model.js";
import { known } from "./studio-state.js";
import { get } from "./studio-dom.js";

export type FacetId = "structure" | "declared" | "imports" | "calls" | "interfaces" | "diff";

export const mapView: {
  mode: "components" | "modules";
  response: MapResponse | null;
} = { mode: "components", response: null };

let chosenFacet: FacetId | null = null;
let repaintMap: (() => void) | null = null;
export function chooseFacet(id: FacetId) {
  chosenFacet = id;
  repaintMap?.();
}
export function onRepaint(action: (() => void) | null) {
  repaintMap = action;
}

export function mapSearchArgs(parent: string, text: string, response = mapView.response) {
  return response?.scope_truncated && response.parent === parent
    ? { text, parent } : { text };
}

// A facet selects published relation kinds. It never computes a relation.
export const facets: { id: FacetId; label: string; kinds: readonly string[] }[] = [
  { id: "structure", label: "Structure", kinds: [] },
  { id: "declared", label: "Declared", kinds: ["requires"] },
  { id: "imports", label: "Imports", kinds: ["import", "import_site"] },
  { id: "calls", label: "Calls", kinds: ["call", "source_call"] },
  { id: "interfaces", label: "Interfaces", kinds: ["interface"] },
  { id: "diff", label: "Diff", kinds: [] },
];

const declaredFacets: readonly FacetId[] = ["declared", "interfaces"];
const observedFacets: readonly FacetId[] = ["imports", "calls"];

// Returns why a facet is not offered, or null when it is offered. Diff stays in the Native report.
export function facetRefusal(id: FacetId, artifact: ArtifactKind, observedOnly: boolean): string | null {
  const noContract = artifact === "discovery" || observedOnly;
  if (id === "diff") {
    return artifact === "verification" && !noContract ? null
      : "Not offered: a Diff needs a contract and a source scan.";
  }
  if (artifact === "target" && observedFacets.includes(id)) return "Not offered: a target has no source scan.";
  if (noContract && declaredFacets.includes(id)) return "Not offered: Discovery reads no contract.";
  return null;
}

export const originLabels: Record<RelationOrigin, string> = {
  declared: "Declared", observed_static: "Observed (static)", runtime_observed: "Runtime observed", unknown: "UNKNOWN",
};

export const scopeLabels: Record<ScopeClass, string> = {
  internal: "Internal", boundary: "Outside scope (in repository)", external: "External", untargeted: "No linked target",
};

export function declaredSignature(item: StudioItem) {
  if (item.kind !== "function" && item.kind !== "method") return null;
  const parameters = item.parameters ?? [];
  if (!item.signature_complete && !parameters.length && item.returns == null) return "Declared signature absent";
  const input = parameters.map((parameter) => `${parameter.name}: ${parameter.annotation ?? "absent"}`).join(", ");
  return `(${input}) → ${item.returns ?? "absent"}${item.signature_complete ? "" : " · incomplete"}`;
}

export function externalResources(response: MapResponse) {
  const resources = new Map<string, StudioEdge[]>();
  for (const edge of response.edges) {
    if (edge.scope_class !== "external" || edge.target === null) continue;
    const records = resources.get(edge.target);
    if (records) records.push(edge);
    else resources.set(edge.target, [edge]);
  }
  return resources;
}

export function mapDisplayCounts(response: MapResponse, shown: ReadonlySet<string>) {
  const counts = {
    internal: { ...response.scope_counts.internal },
    boundary: { ...response.scope_counts.boundary },
    external: { ...response.scope_counts.external },
    untargeted: { ...response.scope_counts.untargeted },
  };
  for (const edge of response.edges) {
    if (!edge.drawn || shown.has(edge.id)) continue;
    counts[edge.scope_class].drawn -= 1;
    counts[edge.scope_class].not_drawn += edge.count ?? 1;
  }
  return counts;
}

export function derivedMapGroup(item: StudioItem | undefined) {
  return !!item && ["layer", "directory", "file_group"].includes(item.kind);
}

export function mapEdgeName(edge: StudioEdge) {
  const direction = relationDirection(edge);
  const short = edge.resolution === "resolved" && ["import", "call"].includes(edge.kind) && direction.length <= 32;
  const name = edge.title ?? (short ? direction : relationLabel(edge));
  return edge.count && edge.count > 1 ? name + " × " + edge.count.toLocaleString() : name;
}

export function relationDirection(edge: StudioEdge, current?: string | null) {
  const directions: Record<string, [string, string]> = {
    call: ["calls", "called by"],
    source_call: ["may call", "may be called by"],
    import: ["imports", "imported by"],
    import_site: ["imports", "imported by"],
    requires: ["requires", "required by"],
    interface: ["declares an interface to", "declared interface from"],
  };
  const [outbound, inbound] = directions[edge.kind] ?? ["→", "←"];
  const source = known.get(edge.source);
  const target = edge.target ? known.get(edge.target) : undefined;
  const from = source?.display_name ?? source?.name ?? edge.source_name ?? edge.source;
  const to = edge.declaration ?? target?.display_name ?? target?.name ?? edge.target_name ?? edge.target ?? "UNKNOWN target";
  if (current === edge.target) return inbound + " " + from;
  if (current === edge.source) return outbound + " " + to;
  const site = edge.kind === "source_call" ? edge.evidence?.find((item) => item.role === "call_site") : undefined;
  return from + (site ? ":" + site.line : "") + " " + outbound + " " + to;
}

export function relationLabel(edge: StudioEdge) {
  const kinds: Record<string, string> = { requires: "Requires", import: "Import", import_site: "Import · observed, static", interface: "Interface", call: "Call", source_call: "Call target", inferred_receiver: "Inferred receiver" };
  const kind = kinds[edge.kind] ?? edge.kind;
  if (edge.kind === "call" && edge.resolution !== "resolved") return kind + " · UNKNOWN";
  const statuses: Record<string, string> = { unresolved: " · UNKNOWN", declared: " · Declared", candidate: " · UNKNOWN" };
  const status = statuses[edge.resolution] ?? "";
  return kind + status;
}

// The chosen facet, or the first offered facet that has a drawable relation in this scope.
export function activeFacet(response: MapResponse, artifact: ArtifactKind): FacetId {
  const observedOnly = response.coverage?.observed_only === true;
  const offered = (id: FacetId) => !facetRefusal(id, artifact, observedOnly);
  if (chosenFacet && offered(chosenFacet)) return chosenFacet;
  const found = facets.find((facet) => facet.kinds.length && offered(facet.id) && response.edges.some((edge) =>
    edge.drawn && edge.scope_class === "internal" && edge.target !== null && edge.source !== edge.target
      && facet.kinds.includes(edge.kind)));
  return found?.id ?? "structure";
}

export function paintFacets(response: MapResponse, artifact: ArtifactKind) {
  const selected = activeFacet(response, artifact);
  for (const node of get("map-facets").querySelectorAll<HTMLButtonElement>("button")) {
    const facet = facets.find((item) => item.id === node.dataset.facet);
    if (!facet) continue;
    const refusal = facetRefusal(facet.id, artifact, response.coverage?.observed_only === true);
    node.disabled = refusal !== null;
    node.setAttribute("aria-pressed", String(facet.id === selected));
    node.title = refusal ?? (facet.id === "diff"
      ? "Diff is shown in the Native report" : "Show " + facet.label.toLowerCase() + " relations");
  }
}
