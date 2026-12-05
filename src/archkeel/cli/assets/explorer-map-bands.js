export const tileWidth = 162;
export const tileHeight = 62;
const padding = 14;
const gap = 12;
const tileGap = 28;
const header = 42;
const defaultHeight = 800;
export function placeArchitectureBands(response, choices) {
    const ids = new Set(response.groups.map((group) => group.id));
    const owner = (item) => item.parent && ids.has(item.parent) ? item.parent : response.parent;
    const byId = new Map(response.groups.map((group) => [group.id, group]));
    const groups = [...response.groups].sort((a, b) => (b.layer_rank ?? -1) - (a.layer_rank ?? -1) || a.id.localeCompare(b.id));
    const folded = new Set([response.parent, ...ids].filter((id) => choices.get(id) ?? (id === response.parent ? response.items.filter((item) => owner(item) === id).length > 30
        : response.items.length > 36 || response.items.filter((item) => owner(item) === id).length > 5)));
    function arrange() {
        const frames = new Map();
        const boxes = new Map();
        function place(id, left, top, minimum) {
            let y = top + header;
            let width = minimum;
            if (!folded.has(id)) {
                for (const group of groups.filter((item) => owner(item) === id)) {
                    const box = place(group.id, left + padding, y, 372);
                    frames.set(group.id, box);
                    width = Math.max(width, box.right - left + padding);
                    y = box.bottom + gap;
                }
                const items = response.items.filter((item) => owner(item) === id);
                for (let start = 0; start < items.length; start += 5) {
                    const row = items.slice(start, start + 5);
                    for (const [index, item] of row.entries()) {
                        const x = left + padding + index * (tileWidth + tileGap);
                        boxes.set(item.id, { left: x, right: x + tileWidth, top: y, bottom: y + tileHeight });
                    }
                    width = Math.max(width, 2 * padding + row.length * (tileWidth + tileGap) - tileGap);
                    y += tileHeight + tileGap;
                }
            }
            else if (id === response.parent) {
                y += 33;
            }
            const bottom = folded.has(id) && id !== response.parent ? top + 36
                : y + padding - (y > top + header ? gap : 0);
            return { left, right: left + width, top, bottom };
        }
        const root = place(response.parent, 0, 0, 250);
        // Every band is as wide as the box that holds it.
        const depth = (id) => (ids.has(owner(byId.get(id))) ? 1 + depth(owner(byId.get(id))) : 0);
        for (const group of [...groups].sort((a, b) => depth(a.id) - depth(b.id))) {
            const frame = frames.get(group.id);
            const holder = owner(group) === response.parent ? root : frames.get(owner(group));
            if (frame && holder)
                frames.set(group.id, { ...frame, right: holder.right - padding });
        }
        return { boxes, frames, folded, underlay: { width: root.right, height: Math.max(root.bottom, 86) } };
    }
    let layout = arrange();
    for (const id of [...groups.map((group) => group.id), response.parent]) {
        if (layout.underlay.height <= defaultHeight)
            break;
        if (choices.has(id) || folded.has(id))
            continue;
        folded.add(id);
        layout = arrange();
    }
    return layout;
}
