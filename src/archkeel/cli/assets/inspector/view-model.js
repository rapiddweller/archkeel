export const PAGE_SIZE = 50;
export const KIND_NOTE = "The kind of an exported symbol is not published.";
export function surface(item, query, limit) {
    const names = item.public_names ?? (item.public ?? []).map(identity => ({ identity, display_name: identity }));
    const text = query.trim().toLowerCase();
    const matches = names.filter(name => name.display_name.toLowerCase().includes(text) ||
        name.identity.toLowerCase().includes(text));
    return { total: names.length, matches: matches.length, items: matches.slice(0, limit) };
}
export function count(value) {
    return value === null ? "not measured: Target has no source verification" :
        value === undefined ? "not established" : String(value);
}
export function currentReply(request, current) {
    return request === current;
}
export function mapConnections(edges, items, id) {
    const parents = new Map(items.map(item => [item.id, item.parent]));
    const inside = (endpoint) => {
        const seen = new Set();
        for (let key = endpoint; key && !seen.has(key); key = parents.get(key) ?? null) {
            if (key === id)
                return true;
            seen.add(key);
        }
        return false;
    };
    const incoming = [];
    const outgoing = [];
    for (const edge of edges) {
        const from = inside(edge.source);
        const to = inside(edge.target);
        if (edge.source === id || (from && !to))
            outgoing.push(edge);
        if (edge.target === id || (to && !from))
            incoming.push(edge);
    }
    return { incoming, outgoing };
}
const kinds = new Map([
    ["requires", "Requires"], ["interface", "Interface"], ["import", "Import"],
    ["import_site", "Import · observed, static"], ["call", "Call"],
]);
const origins = new Map([
    ["declared", "declared"], ["observed_static", "observed, static"],
    ["runtime_observed", "observed at run time"], ["observed", "observed"], ["unknown", "origin unknown"],
]);
export function relationKind(kind) {
    return kinds.get(kind) ?? kind;
}
export function groupConnections(edges) {
    const groups = new Map();
    for (const edge of edges) {
        const origin = "origin" in edge && typeof edge.origin === "string" ? edge.origin :
            typeof edge.provenance === "object" ? edge.provenance.kind : edge.provenance;
        const id = JSON.stringify([edge.kind, origin, edge.resolution]);
        const originInLabel = edge.kind === "import_site" && (origin === "observed" || origin === "observed_static");
        const group = groups.get(id) ?? {
            id, label: relationKind(edge.kind), origin: origin === undefined || originInLabel ? undefined : origins.get(origin),
            resolution: edge.resolution, count: 0, relations: [],
        };
        group.relations.push(edge);
        group.count += edge.count ?? 1;
        groups.set(id, group);
    }
    return [...groups.values()];
}
export function identity(item) {
    const rows = [
        { label: "Kind", value: item.kind },
        { label: "Name", value: item.display_name ?? item.name },
        { label: "Id", value: item.id, monospace: true },
    ];
    const missing = [];
    if (item.layer)
        rows.push({ label: "Layer", value: item.layer });
    else
        missing.push("layer");
    if (item.language)
        rows.push({ label: "Language", value: item.language });
    else
        missing.push("language");
    if (item.path)
        rows.push({ label: "Path", value: item.path });
    else
        missing.push("path");
    if (item.is_planned || item.planned === true)
        rows.push({ label: "Status", value: "planned" });
    else
        missing.push("status");
    if (item.module_count !== undefined)
        rows.push({ label: "Modules", value: count(item.module_count) });
    return { rows, missing };
}
export function surfaceCount(matches, total) {
    return `${matches} of ${total}`;
}
export function unpublished(missing) {
    return missing.length ? `Not published: ${missing.join(", ")}` : null;
}
export function sectionState(input) {
    if (!input.loaded && !input.failed)
        return { label: "Not loaded", reason: null };
    if (input.failed)
        return { label: "Unknown", reason: "The request failed." };
    if (input.count === null)
        return { label: "Unknown", reason: "The count is not published." };
    if (input.hasMore)
        return { label: "Unknown", reason: "More pages are available." };
    if (input.reason)
        return { label: "Unknown", reason: input.reason };
    if (!input.complete)
        return { label: "Unknown", reason: "Coverage is incomplete or not published." };
    if (input.count === 0)
        return { label: "None (confirmed)", reason: null };
    return { label: "Available", reason: null };
}
