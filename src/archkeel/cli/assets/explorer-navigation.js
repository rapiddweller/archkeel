import { api } from "./studio-api.js";
import { state, pageTrails } from "./studio-state.js";
import { get, details, element, viewport, notice, button, selectionHeading, showError } from "./studio-dom.js";
import { breadcrumbs, entryPointNotes, readEdges, updateOverview } from "./explorer.js";
import { mapScope, mapSearchArgs, setStoryLink, setMapControls, showMapResponse, setMapTree } from "./explorer-map.js";
import { mapEdgeName } from "./explorer-map-view.js";
import { layoutMap, mapPage } from "./explorer-map-layout.js";
import { itemKind, paintCards } from "./explorer-uml.js";
function isMap(response) {
    return "groups" in response && "edges" in response;
}
export function createNavigation(actions, stopStoryPlayback) {
    async function showScope(ancestors, query = null) {
        const request = ++state.request;
        stopStoryPlayback();
        const current = ancestors.at(-1);
        const trail = query || state.search ? [""] : (pageTrails.get(current.id) ?? [""]);
        const cursor = trail.at(-1) ?? "";
        const useMap = mapScope(current, query);
        let response, layout;
        try {
            response = await (useMap ? mapPage(current, null)
                : api(query ? "search" : "children", { ...(query ? mapSearchArgs(current.id, query) : { parent: current.id }), limit: 12, cursor }));
            if (request !== state.request)
                return;
            if (isMap(response)) {
                const first = response;
                const groups = new Map(first.groups.map((group) => [group.id, group]));
                const edges = new Map(first.edges.map((edge) => [edge.id, edge]));
                let next = first.next_cursor;
                while (next) {
                    const page = await mapPage(current, next);
                    if (request !== state.request)
                        return;
                    if (page.snapshot !== first.snapshot || page.parent !== first.parent || page.next_cursor === next) {
                        throw new Error("The architecture scope changed while loading.");
                    }
                    first.items.push(...page.items);
                    for (const group of page.groups)
                        groups.set(group.id, group);
                    for (const edge of page.edges)
                        edges.set(edge.id, edge);
                    first.edges_truncated = true;
                    next = page.next_cursor;
                }
                first.groups = [...groups.values()];
                first.edges = [...edges.values()];
                first.next_cursor = null;
            }
            if (isMap(response) && response.items.length)
                layout = await layoutMap(response, mapEdgeName);
            if (request !== state.request)
                return;
        }
        catch (error) {
            if (request === state.request)
                showError(error, () => showScope(ancestors, query));
            return;
        }
        setStoryLink(null);
        get("story-controls").hidden = true;
        get("view-title").textContent = "Architecture whiteboard";
        if (query || state.search)
            pageTrails.clear();
        const active = new Set(ancestors.map((item) => item.id));
        for (const id of pageTrails.keys())
            if (!active.has(id))
                pageTrails.delete(id);
        const selection = current.id === state.ancestors.at(-1)?.id && query === state.search ? state.selected : null;
        state.ancestors = ancestors;
        state.selected = selection;
        state.items = response.items;
        state.edges = [];
        state.cursor = response.next_cursor;
        state.search = query;
        viewport.scrollTo(0, 0);
        notice.textContent = "";
        setMapControls(true);
        breadcrumbs(showScope);
        get("map").setAttribute("aria-pressed", "true");
        get("story").setAttribute("aria-pressed", "false");
        const kind = itemKind(current, response.coverage?.observed_only);
        const group = ["component", "layer", "directory", "file_group"].includes(current.kind);
        selectionHeading(query ? "Search results" : current.name, query ? "Search" : group ? kind + " · includes descendants" : kind);
        details.append(element("p", "Select an element or open it with Enter or a double-click."));
        if (current.kind === "part") {
            const part = response.coverage?.parts?.find((item) => "part:" + item.part === current.id);
            entryPointNotes(current.name, part?.entry_points);
        }
        if (current.kind === "class") {
            const coverage = current.member_coverage ?? {};
            for (const [kind, label] of [["property", "Properties"], ["method", "Methods"]]) {
                const status = coverage[kind] ?? (current.members_complete ? "complete" : "unknown");
                details.append(element("p", label + " · " + status + " coverage", "meta"));
            }
        }
        if (current.source)
            details.append(button("Open source", () => actions.showSource(current.source), "detail-btn"));
        pageTrails.set(current.id, trail);
        get("previous").hidden = get("more").hidden = true;
        if (current.id === "system" && !query)
            updateOverview(response);
        if (isMap(response))
            return showMapResponse(response, request, actions, layout);
        setMapTree(current, response, query, actions);
        paintCards(actions);
        try {
            await readEdges(actions.drawArrows);
        }
        catch (error) {
            if (request === state.request)
                showError(error, () => showScope(ancestors, query));
        }
    }
    async function changePage(forward) {
        const scope = state.ancestors.at(-1).id;
        const trail = pageTrails.get(scope);
        if (!trail || (forward ? !state.cursor : trail.length < 2))
            return;
        const next = forward ? [...trail, state.cursor] : trail.slice(0, -1);
        const request = ++state.request;
        const current = state.ancestors.at(-1);
        const useMap = mapScope(current, state.search);
        const cursor = next.at(-1) ?? "";
        const args = state.search ? mapSearchArgs(scope, state.search) : { parent: scope };
        const result = await (useMap ? mapPage(current, cursor)
            : api(state.search ? "search" : "children", { ...args, cursor, limit: 12 }));
        if (request !== state.request)
            return;
        pageTrails.set(scope, next);
        state.items = result.items;
        state.cursor = result.next_cursor;
        if (isMap(result))
            return showMapResponse(result, request, actions);
        setMapTree(current, result, state.search, actions);
        paintCards(actions);
        viewport.scrollTo(0, 0);
        await readEdges(actions.drawArrows);
    }
    return { showScope, changePage };
}
