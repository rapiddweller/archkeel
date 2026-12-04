import type { MapResponse, RelationOrigin, ScopeClass, StudioEdge, StudioItem } from "./studio-model.js";
import { known } from "./studio-state.js";
import type { MapScene } from "./explorer-map-layout.js";

export const mapView: {
  mode: "components" | "modules";
  response: MapResponse | null;
  scene: MapScene | null;
} = { mode: "components", response: null, scene: null };

export const originLabels: Record<RelationOrigin, string> = {
  declared: "Declared", observed_static: "Observed (static)", runtime_observed: "Runtime observed", unknown: "UNKNOWN",
};

export const scopeLabels: Record<ScopeClass, string> = {
  internal: "Internal", boundary: "Outside scope (in repository)", external: "External", untargeted: "No linked target",
};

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
    component_import: ["imports", "imported by"],
    import_site: ["imports", "imported by"],
    requires: ["requires", "required by"],
    interface: ["declares an interface to", "declared interface from"],
  };
  const [outbound, inbound] = directions[edge.kind] ?? ["→", "←"];
  const from = known.get(edge.source)?.name ?? edge.source_name ?? edge.source;
  const to = edge.declaration ?? (edge.target ? known.get(edge.target)?.name : undefined) ?? edge.target_name ?? edge.target ?? "UNKNOWN target";
  if (current === edge.target) return inbound + " " + from;
  if (current === edge.source) return outbound + " " + to;
  const site = edge.kind === "source_call" ? edge.evidence?.find((item) => item.role === "call_site") : undefined;
  return from + (site ? ":" + site.line : "") + " " + outbound + " " + to;
}

export function relationLabel(edge: StudioEdge) {
  const kinds: Record<string, string> = { requires: "Requires", import: "Import", component_import: "Import · model component", import_site: "Import · observed, static", interface: "Interface", call: "Call", source_call: "Call target", inferred_receiver: "Inferred receiver" };
  const kind = kinds[edge.kind] ?? edge.kind;
  if (edge.kind === "call" && edge.resolution !== "resolved") return kind + " · UNKNOWN";
  const statuses: Record<string, string> = { unresolved: " · UNKNOWN", declared: " · Declared", candidate: " · UNKNOWN" };
  const status = statuses[edge.resolution] ?? "";
  return kind + status;
}
