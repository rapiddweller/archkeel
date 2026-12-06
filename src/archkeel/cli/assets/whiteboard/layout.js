import { cardDetails, isOperation } from "./card-details.js";
import { bundleId } from "./relations.js";
const packingGap = 18;
const packing = {
    "elk.algorithm": "rectpacking",
    "elk.rectpacking.trybox": "false",
    "elk.rectpacking.widthApproximation.optimizationGoal": "ASPECT_RATIO",
    "elk.rectpacking.orderBySize": "true",
    "elk.aspectRatio": "1.85",
    "elk.spacing.nodeNode": String(packingGap),
};
const layerWidth = 192;
const layerHeight = 108;
const orthogonal = {
    "elk.algorithm": "layered",
    "elk.direction": "RIGHT",
    "elk.edgeRouting": "ORTHOGONAL",
    "elk.layered.cycleBreaking.strategy": "GREEDY",
    "elk.layered.spacing.nodeNodeBetweenLayers": "56",
    "elk.spacing.nodeNode": "16",
    "elk.spacing.edgeEdge": "4",
    "elk.layered.spacing.edgeEdgeBetweenLayers": "4",
};
export const denseRelationLimit = 32;
const packedRelationLimit = 100;
const packedCardMinimum = 24;
const packedGap = 16;
// Shared lanes leave more space for cards in dense scopes.
const denseSpacing = {
    "elk.layered.mergeEdges": "true",
    "elk.spacing.edgeEdge": "2",
    "elk.layered.spacing.edgeEdgeBetweenLayers": "2",
    "elk.spacing.portPort": "2",
};
export function pageItems({ groups, items, stubs }) {
    const entries = new Map(stubs.map((item) => [item.id, item]));
    for (const item of [...groups, ...items])
        entries.set(item.id, item);
    return entries;
}
export function packMap({ groups, items }, relationCount) {
    return groups.length === 0 && items.length >= packedCardMinimum && relationCount > packedRelationLimit &&
        items.every(item => item.kind === "component" || item.kind === "module");
}
export function buildLayoutGraph(page, relations, collapsed = new Set()) {
    const groups = new Set(page.groups.map((group) => group.id));
    const byParent = new Map();
    const entries = pageItems(page);
    const outside = new Set(page.stubs.map(item => item.id));
    const packed = packMap(page, relations.length);
    const compact = collapsed.size > 0 || outside.size > 1;
    const routed = packed ? [] : relations;
    const dense = routed.length > denseRelationLimit ? denseSpacing : {};
    function groupParent(item) {
        // A group with a missing or cyclic parent still has a place on this page.
        const seen = new Set([item.id]);
        for (let parent = item.parent; parent && groups.has(parent); parent = entries.get(parent)?.parent) {
            if (seen.has(parent))
                return page.parent;
            seen.add(parent);
        }
        return item.parent && groups.has(item.parent) ? item.parent : page.parent;
    }
    const ordered = [...entries.values()].sort((a, b) => (b.layer_rank ?? -1) - (a.layer_rank ?? -1) || a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
    for (const item of ordered) {
        const owner = groupParent(item);
        const siblings = byParent.get(owner) ?? [];
        siblings.push(item);
        byParent.set(owner, siblings);
    }
    const rootItems = byParent.get(page.parent) ?? [];
    const ranked = rootItems.filter(item => groups.has(item.id) && item.kind === "layer" && item.layer_rank != null);
    const vertical = ranked.length > 0;
    const partitions = new Map(ranked.map((item, index) => [item.id, index]));
    function branch(parent) {
        return (byParent.get(parent) ?? []).map((item) => {
            const partition = vertical && parent === page.parent ? {
                "elk.partitioning.partition": String(partitions.get(item.id) ?? ranked.length),
            } : {};
            if (groups.has(item.id)) {
                const layer = collapsed.has(item.id);
                const width = layer ? layerWidth : 258;
                const height = layer ? layerHeight : 62;
                const children = branch(item.id);
                // ELK reads a compound node's minimum size before it rotates the layout.
                const minimum = vertical && children.length ? `(${height},${width})` : `(${width},${height})`;
                const top = layer ? height : vertical ? 50 : 61;
                const bottom = vertical ? 12 : 16;
                return {
                    id: item.id, width, height, children,
                    layoutOptions: {
                        ...(routed.length || vertical ? dense : packing),
                        ...partition,
                        "elk.nodeSize.constraints": "MINIMUM_SIZE",
                        "elk.nodeSize.minimum": minimum,
                        "elk.padding": `[top=${top},left=16,bottom=${bottom},right=16]`,
                    },
                };
            }
            const detail = cardDetails(item).join(" · ");
            const wide = isOperation(item) || item.annotation !== undefined;
            if (packed && !wide)
                return { id: item.id, width: 158, height: 58 };
            if (compact && !wide)
                return { id: item.id, width: outside.has(item.id) ? 128 : 158, height: 58, layoutOptions: partition };
            return { id: item.id, width: wide ? 388 : 180, height: wide ? 52 + 16 * Math.ceil(detail.length / 46) : 68,
                layoutOptions: partition };
        });
    }
    const interfaceGap = Math.max(compact ? 31 : 56, ...routed.filter(({ kind }) => kind === "interface")
        .map(({ relations }) => Math.min(290, 40 + (relations[0].title?.length ?? 18) * 7)));
    const graph = {
        id: page.parent,
        layoutOptions: vertical ? {
            ...orthogonal,
            "elk.direction": "DOWN",
            "elk.hierarchyHandling": "INCLUDE_CHILDREN",
            "elk.partitioning.activate": "true",
            "elk.separateConnectedComponents": "false",
            "elk.layered.spacing.nodeNodeBetweenLayers": "10",
            "elk.layered.spacing.edgeNodeBetweenLayers": "4",
            ...dense,
        } : routed.length ? {
            ...orthogonal,
            "elk.hierarchyHandling": "INCLUDE_CHILDREN",
            "elk.layered.spacing.nodeNodeBetweenLayers": String(interfaceGap),
            ...dense,
        } : packed ? { ...packing, "elk.spacing.nodeNode": String(packedGap), "elk.aspectRatio": "2.25" } : packing,
        children: branch(page.parent),
        edges: routed.map(bundle => ({ id: bundleId(bundle), sources: [bundle.source.id], targets: [bundle.target.id] })),
    };
    return { graph, vertical };
}
export function packedRoute(source, target, index) {
    const start = { x: source.position.x + source.width, y: source.position.y + source.height / 2 };
    const end = { x: target.position.x, y: target.position.y + target.height / 2 };
    const lane = packedGap / 2 + (index % 3 - 1) * 3;
    const exit = start.x + lane;
    const entry = end.x - lane;
    // The gutter above each row keeps long lines clear of the cards.
    const row = source.position.y - lane;
    return [[start, { x: exit, y: start.y }, { x: exit, y: row }, { x: entry, y: row },
            { x: entry, y: end.y }, end]];
}
export function readLayout(graph) {
    const nodes = [];
    const offsets = new Map();
    const edges = [];
    function visit(entry, parent, parentId) {
        const position = { x: entry.x ?? 0, y: entry.y ?? 0 };
        const offset = { x: parent.x + position.x, y: parent.y + position.y };
        offsets.set(entry.id, offset);
        if (entry !== graph) {
            nodes.push({ id: entry.id, position, width: entry.width ?? 0, height: entry.height ?? 0, parentId });
        }
        for (const edge of entry.edges ?? [])
            edges.push({ edge, owner: entry.id });
        for (const child of entry.children ?? [])
            visit(child, offset, entry === graph ? undefined : entry.id);
    }
    visit(graph, { x: 0, y: 0 });
    const routes = new Map();
    for (const { edge, owner } of edges) {
        const offset = offsets.get(edge.container ?? owner);
        if (!offset)
            continue;
        const route = (edge.sections ?? []).map((section) => [section.startPoint, ...(section.bendPoints ?? []), section.endPoint]
            .map(({ x, y }) => ({ x: x + offset.x, y: y + offset.y })));
        if (route.length)
            routes.set(edge.id, route);
    }
    return { nodes, routes };
}
export function declaredLayout(umlNodes, edges) {
    return {
        id: "declared-uml",
        layoutOptions: { ...orthogonal, "elk.layered.spacing.nodeNodeBetweenLayers": "120" },
        children: umlNodes,
        edges,
    };
}
