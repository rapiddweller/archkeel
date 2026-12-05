import { canvas, cards, details, get, viewport } from "./studio-dom.js";
import { state } from "./studio-state.js";
import { fetchMapPage } from "./studio-api.js";
export function panMapTo(card) {
    if (!card)
        return;
    const box = card.getBoundingClientRect();
    const stage = viewport.getBoundingClientRect();
    viewport.scrollBy(box.x - stage.x - (stage.width - box.width) / 2, box.y - stage.y - (stage.height - box.height) / 2);
}
export function mapPosition(node, x, y, width, height) {
    node.style.left = x + "px";
    node.style.top = y + "px";
    if (width)
        node.style.width = width + "px";
    if (height)
        node.style.height = height + "px";
}
export function zoomMap(delta, _whole = false) {
    const plane = cards.querySelector(".map-plane");
    if (!plane)
        return false;
    const inset = 2 * parseFloat(getComputedStyle(canvas).paddingInlineEnd);
    const canvasFit = (viewport.clientWidth - inset - 12) / plane.offsetWidth;
    const heightFit = (viewport.clientHeight - 84) / plane.offsetHeight;
    const scale = delta
        ? Math.max(.12, Math.min(2.4, (parseFloat(plane.style.zoom) || 1) * (delta > 0 ? 1.2 : 1 / 1.2)))
        : Math.max(.70, Math.min(1.24, canvasFit, heightFit));
    plane.style.zoom = String(scale);
    get("zoom-level").textContent = Math.round(scale * 100) + "%";
    get("zoom-in").disabled = scale >= 2.4;
    get("zoom-out").disabled = scale <= .12;
    if (!delta)
        viewport.scrollTo(0, 0);
    return true;
}
export async function loadMapScope(current, active, tree = false) {
    const view = current.id === "system" || current.kind === "part" ? "components" : tree ? "hierarchy" : "contents";
    let scope;
    let cursor = null;
    const cursors = new Set();
    do {
        const page = await fetchMapPage(current.id, view, cursor, 200);
        if (!active())
            return null;
        if (!page.snapshot || page.parent !== current.id || page.view !== view
            || page.scope_complete !== (page.next_cursor === null)
            || (scope && (page.snapshot !== scope.snapshot || page.total !== scope.total
                || page.group_total !== scope.group_total || page.stub_total !== scope.stub_total
                || page.edge_total !== scope.edge_total))) {
            throw new Error("The map pages do not describe the same snapshot and scope.");
        }
        if (!scope)
            scope = page;
        else {
            scope.items.push(...page.items);
            scope.groups.push(...page.groups);
            scope.stubs.push(...page.stubs);
            scope.edges.push(...page.edges);
        }
        cursor = page.next_cursor;
        if (cursor && cursors.has(cursor))
            throw new Error("The map repeats a page.");
        if (cursor)
            cursors.add(cursor);
    } while (cursor);
    if ((scope.total !== null && scope.items.length !== scope.total) ||
        scope.groups.length !== scope.group_total
        || scope.stubs.length !== scope.stub_total || scope.edges.length !== scope.edge_total) {
        throw new Error("The map is missing records.");
    }
    const nodes = [...scope.items, ...scope.groups, ...scope.stubs];
    if (new Set(nodes.map((node) => node.id)).size !== nodes.length
        || new Set(scope.edges.map((edge) => edge.id)).size !== scope.edges.length) {
        throw new Error("The map repeats a record.");
    }
    return { ...scope, next_cursor: null, scope_complete: true };
}
const wideMap = matchMedia("(min-width: 1100px)");
let treeOpen = null;
let mapInspectorOpen = false;
export function structure(open) {
    get("structure-pane").hidden = !open;
    get("structure-toggle").setAttribute("aria-pressed", String(open));
}
export function showMapPanes(active) {
    if (!active) {
        if (get("map").getAttribute("aria-pressed") === "true")
            mapInspectorOpen = !details.hidden;
        structure(false);
        inspector(true);
    }
    else {
        structure(treeOpen ?? wideMap.matches);
        if (get("story").getAttribute("aria-pressed") === "true")
            inspector(mapInspectorOpen);
    }
}
export function bindMapPanes() {
    structure(wideMap.matches);
    inspector(false);
    wideMap.addEventListener("change", () => {
        if (treeOpen === null && !state.search && get("map").getAttribute("aria-pressed") === "true") {
            structure(wideMap.matches);
            zoomMap(0);
        }
    });
    get("structure-toggle").addEventListener("click", () => {
        treeOpen = get("structure-pane").hidden;
        structure(treeOpen);
        zoomMap(0);
    });
    get("inspector-toggle").addEventListener("click", () => {
        inspector(details.hidden);
        if (!details.hidden)
            details.focus({ preventScroll: true });
    });
    new ResizeObserver(() => zoomMap(0)).observe(viewport);
}
export function inspector(open) {
    if (details.hidden === !open)
        return;
    details.hidden = !open;
    get("inspector-toggle").setAttribute("aria-pressed", String(open));
}
