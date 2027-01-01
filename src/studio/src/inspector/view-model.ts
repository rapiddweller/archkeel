import type { MapEdge, RelationKind, StudioEdge, StudioItem } from "../model/studio-model.js";

export const PAGE_SIZE = 50;
export const KIND_NOTE = "The kind of an exported symbol is not published.";

export function surface(item: StudioItem, query: string, limit: number) {
  const names = item.public_names ?? (item.public ?? []).map(identity => ({ identity, display_name: identity }));
  const text = query.trim().toLowerCase();
  const matches = names.filter(name => name.display_name.toLowerCase().includes(text) ||
    name.identity.toLowerCase().includes(text));
  return { total: names.length, matches: matches.length, items: matches.slice(0, limit) };
}

export function count(value: number | null | undefined): string {
  return value === null ? "not measured" :
    value === undefined ? "not established" : String(value);
}

export function mapConnections(edges: MapEdge[], items: StudioItem[], id: string) {
  const parents = new Map(items.map(item => [item.id, item.layer_group ?? item.parent]));
  const inside = (endpoint: string | null) => {
    const seen = new Set<string>();
    for (let key = endpoint; key && !seen.has(key); key = parents.get(key) ?? null) {
      if (key === id) return true;
      seen.add(key);
    }
    return false;
  };
  const incoming: MapEdge[] = [];
  const outgoing: MapEdge[] = [];
  for (const edge of edges) {
    const from = inside(edge.source);
    const to = inside(edge.target);
    if (edge.source === id || (from && !to)) outgoing.push(edge);
    if (edge.target === id || (to && !from)) incoming.push(edge);
  }
  return { incoming, outgoing };
}

const kinds: Record<RelationKind, string> = {
  requires: "Requires", interface: "Interface", import: "Import",
  import_site: "Import · observed, static", call: "Call", source_call: "Call target",
  inferred_receiver: "Inferred receiver",
};
const origins = new Map([
  ["declared", "declared"], ["observed_static", "observed, static"],
  ["runtime_observed", "observed at run time"], ["observed", "observed"], ["unknown", "origin unknown"],
]);

// The fallback keeps the raw name of a kind that the table lacks. The Architecture Client refuses such a kind,
// so only a caller that bypasses the client reaches it (tests/test_explorer_inspector.py pins it).
export function relationKind(kind: RelationKind): string {
  return kinds[kind] ?? kind;
}

export function groupConnections<T extends StudioEdge>(edges: T[]) {
  const groups = new Map<string, { id: string; label: string; origin?: string; resolution: string; relations: T[] }>();
  for (const edge of edges) {
    const origin = "origin" in edge && typeof edge.origin === "string" ? edge.origin :
      typeof edge.provenance === "object" ? edge.provenance.kind : edge.provenance;
    const id = JSON.stringify([edge.kind, origin, edge.resolution]);
    const originInLabel = edge.kind === "import_site" && (origin === "observed" || origin === "observed_static");
    const group = groups.get(id) ?? {
      id, label: relationKind(edge.kind), origin: origin === undefined || originInLabel ? undefined : origins.get(origin),
      resolution: edge.resolution, relations: [],
    };
    group.relations.push(edge);
    groups.set(id, group);
  }
  return [...groups.values()].map(group => ({
    ...group, count: group.relations.reduce((total, edge) => total + (edge.count ?? 1), 0),
  }));
}

export function ownershipRows(item: StudioItem): { label: string; value: string }[] {
  const rows: { label: string; value: string }[] = [];
  if (item.kind !== "component") {
    if (item.module_count !== undefined) rows.push({ label: "Modules", value: count(item.module_count) });
    return rows;
  }
  if (item.direct_module_count !== undefined) {
    rows.push({ label: "Direct modules", value: count(item.direct_module_count) });
  }
  if (item.module_count !== undefined) {
    rows.push({ label: "Subtree modules", value: count(item.module_count) });
  }
  if (item.direct_child_count !== undefined) {
    rows.push({ label: "Direct subcomponents", value: count(item.direct_child_count) });
  }
  return rows;
}

export function identity(item: StudioItem) {
  const rows: { label: string; value: string; monospace?: boolean }[] = [
    { label: "Kind", value: item.kind },
    { label: "Name", value: item.display_name ?? item.name },
    { label: "Id", value: item.id, monospace: true },
  ];
  const missing: string[] = [];
  if (item.layer) rows.push({ label: "Layer", value: item.layer }); else missing.push("layer");
  if (item.language) rows.push({ label: "Language", value: item.language }); else missing.push("language");
  if (item.path) rows.push({ label: "Path", value: item.path }); else missing.push("path");
  if (item.is_planned || item.planned === true) rows.push({ label: "Status", value: "planned" });
  else missing.push("status");
  rows.push(...ownershipRows(item));
  return { rows, missing };
}

export function surfaceCount(matches: number, total: number): string {
  return `${matches} of ${total}`;
}

export function unpublished(missing: string[]): string | null {
  return missing.length ? `Not published: ${missing.join(", ")}` : null;
}

export function sectionState(input: {
  loaded: boolean; loading: boolean; failed: boolean; count: number | null;
  hasMore: boolean; complete: boolean; reason: string | null;
}): { label: string; reason: string | null } {
  if (!input.loaded && !input.failed) return { label: "Not loaded", reason: null };
  if (input.failed) return { label: "Unknown", reason: "The request failed." };
  if (input.count === null) return { label: "Unknown", reason: "The count is not published." };
  if (input.hasMore) return { label: "Unknown", reason: "More pages are available." };
  if (input.reason) return { label: "Unknown", reason: input.reason };
  if (!input.complete) return { label: "Unknown", reason: null };
  if (input.count === 0) return { label: "None (confirmed)", reason: null };
  return { label: "Available", reason: null };
}
