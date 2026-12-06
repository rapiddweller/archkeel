import { publicCount } from "./card-details.js";
const componentLimit = 40;
export function layerOverview({ groups, items }) {
    const components = items.filter(item => item.kind === "component");
    if (components.length <= componentLimit)
        return null;
    const layers = new Map();
    for (const layer of groups) {
        if (layer.kind === "layer")
            layers.set(layer.id, { count: 0, publicCount: 0 });
    }
    for (const item of components) {
        const layer = item.parent ? layers.get(item.parent) : undefined;
        if (!layer)
            continue;
        layer.count++;
        layer.publicCount += publicCount(item) ?? 0;
    }
    return layers.size ? layers : null;
}
export function layerPage(page, layers) {
    return { ...page, items: page.items.filter(({ parent }) => !parent || !layers.has(parent)) };
}
