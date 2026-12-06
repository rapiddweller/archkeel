const facets = new Map([
    ["structure", []],
    ["declared", ["requires"]],
    ["imports", ["import", "import_site"]],
    ["calls", ["call", "source_call"]],
    ["interfaces", ["interface"]],
    ["diff", []],
]);
function hasTarget(edge) {
    return edge.target !== null;
}
export function selectRelations(edges, facet, ids) {
    const kinds = facets.get(facet) ?? [];
    const drawn = [];
    const notDrawn = { otherFacet: 0, publisher: 0, missingEndpoint: 0 };
    const undrawnReasons = new Map();
    for (const edge of edges) {
        if (!kinds.includes(edge.kind))
            notDrawn.otherFacet++;
        else if (edge.drawn !== true) {
            notDrawn.publisher++;
            const { scope_class, reason, resolution } = edge;
            const label = [scope_class, reason ?? resolution].filter(Boolean).join(" · ");
            undrawnReasons.set(label, (undrawnReasons.get(label) ?? 0) + 1);
        }
        else if (!hasTarget(edge) || !ids.has(edge.source) || !ids.has(edge.target))
            notDrawn.missingEndpoint++;
        else
            drawn.push(edge);
    }
    return { drawn, notDrawn, undrawnReasons };
}
function bundleKey({ source, target, kind, origin }) {
    return JSON.stringify([source.id, target.id, kind, origin]);
}
export function bundleId(bundle) {
    return bundle.relations.length === 1 ? bundle.relations[0].id : `bundle:${bundleKey(bundle)}`;
}
export function bundleRelations(entries, page, edges, collapsed) {
    const inside = new Set([...page.items, ...page.groups].map(item => item.id));
    const endpoints = new Map(entries);
    const outside = new Map();
    for (const stub of page.stubs) {
        const owner = stub.context?.filter(item => item.kind === "layer" || item.kind === "directory" || item.kind === "file_group").at(-1);
        const published = owner && owner.id !== page.parent && !inside.has(owner.id) ? owner : stub;
        const endpoint = outside.get(published.id) ?? published;
        endpoints.set(stub.id, endpoint);
        outside.set(endpoint.id, endpoint);
    }
    for (const item of page.items) {
        if (!item.parent || !collapsed.has(item.parent))
            continue;
        const group = entries.get(item.parent);
        if (group)
            endpoints.set(item.id, group);
    }
    const bundles = new Map();
    for (const edge of edges) {
        const source = endpoints.get(edge.source);
        const target = endpoints.get(edge.target);
        if (!source || !target)
            continue;
        const ends = { source, target, kind: edge.kind, origin: edge.origin };
        const key = bundleKey(ends);
        const bundle = bundles.get(key);
        if (bundle)
            bundle.relations.push(edge);
        else
            bundles.set(key, { ...ends, relations: [edge] });
    }
    const lines = [];
    const internal = new Map();
    for (const bundle of bundles.values()) {
        const id = bundle.source.id;
        if (id === bundle.target.id && (collapsed.has(id) || outside.has(id))) {
            const previous = internal.get(id) ?? [];
            previous.push(bundle);
            internal.set(id, previous);
        }
        else {
            lines.push(bundle);
        }
    }
    const referenced = new Set(lines.flatMap(({ source, target }) => [source.id, target.id]));
    for (const id of internal.keys())
        referenced.add(id);
    const stubs = [...outside.values()].filter(item => referenced.has(item.id));
    return { lines, internal, stubs };
}
export function relationSummary({ internal, boundary, external, untargeted }) {
    return {
        outside: boundary.underlying + external.underlying + untargeted.underlying,
        publisherNotDrawn: internal.not_drawn + boundary.not_drawn + external.not_drawn + untargeted.not_drawn,
    };
}
