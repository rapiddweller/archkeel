import { api } from "./studio-api.js";
import { state, pageTrails, system } from "./studio-state.js";
import { get, details, element, viewport, notice, button, selectionHeading, showError } from "./studio-dom.js";
import { breadcrumbs, entryPointNotes, readEdges, updateOverview } from "./explorer.js";
import { isTarget } from "./explorer-artifact.js";
import { mapSearchArgs, prepareMap, prepareTargetFlow, setStoryLink, setMapControls, showMapResponse, setMapTree } from "./explorer-map.js";
import { mapView } from "./explorer-map-view.js";
import { inspector, loadMapScope } from "./explorer-map-layout.js";
import { itemKind, paintCards } from "./explorer-uml.js";
function isMap(response) {
    return "groups" in response && "edges" in response;
}
export function createNavigation(actions, stopStoryPlayback) {
    async function showScope(ancestors, query = null) {
        const request = ++state.request;
        stopStoryPlayback();
        let current = ancestors.at(-1);
        const trail = query || state.search ? [""] : (pageTrails.get(current.id) ?? [""]);
        const cursor = trail.at(-1) ?? "";
        const active = () => request === state.request;
        function failed(error) {
            if (!active())
                return;
            showError(error, () => showScope(ancestors, query));
            if (!query) {
                notice.dataset.scopeState = "partial";
                notice.prepend("Partial scope: " + current.name + ". ");
            }
        }
        let response, prepared = null, targetLayout = null;
        if (!query) {
            notice.dataset.scopeState = "loading";
            notice.textContent = "Loading scope: " + current.name;
        }
        try {
            response = await (query
                ? api("search", { ...mapSearchArgs(current.id, query), limit: 12, cursor })
                : loadMapScope(current, active));
            if (!response || !active())
                return;
            if (isMap(response)) {
                if (isTarget())
                    targetLayout = await prepareTargetFlow(response);
                else
                    prepared = await prepareMap(response, actions);
            }
            if (!active())
                return;
        }
        catch (error) {
            failed(error);
            return;
        }
        setStoryLink(null);
        get("story-controls").hidden = true;
        get("view-title").textContent = "Architecture map";
        if (query || state.search)
            pageTrails.clear();
        const ancestorIds = new Set(ancestors.map((item) => item.id));
        for (const id of pageTrails.keys())
            if (!ancestorIds.has(id))
                pageTrails.delete(id);
        const sameScope = current.id === state.ancestors.at(-1)?.id;
        const selection = sameScope && query === state.search ? state.selected : null;
        if (isMap(response)) {
            const published = response.scope_chain.at(-1);
            const chain = response.scope_chain[0]?.id === system.id
                ? response.scope_chain : [system, ...response.scope_chain];
            if (published?.id === current.id) {
                current = { ...current, ...published };
                ancestors = [...chain.slice(0, -1), current];
            }
            else {
                ancestors = current.id === system.id ? chain : [...chain, current];
            }
        }
        state.ancestors = ancestors;
        state.selected = selection;
        state.items = response.items;
        state.edges = [];
        state.cursor = response.next_cursor;
        state.search = query;
        viewport.scrollTo(0, 0);
        notice.textContent = "";
        delete notice.dataset.scopeState;
        setMapControls(true);
        if (!query && !sameScope)
            inspector(false);
        breadcrumbs(showScope, isMap(response) ? ancestors
            : mapView.response?.parent === current.id ? [system, ...mapView.response.scope_chain] : []);
        get("map").setAttribute("aria-pressed", "true");
        get("story").setAttribute("aria-pressed", "false");
        const kind = itemKind(current, response.coverage?.observed_only);
        const group = ["component", "layer", "directory", "file_group"].includes(current.kind);
        selectionHeading(query ? "Search results" : current.display_name ?? current.name, query ? "Search" : group ? kind + " · includes descendants" : kind);
        details.append(element("p", "Select an element or open it with Enter or a double-click."));
        if (current.kind === "part" && !isTarget()) {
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
        if (isMap(response)) {
            try {
                showMapResponse(response, actions, prepared, targetLayout);
                notice.dataset.scopeState = "complete";
                if (current.declaration_evidence !== undefined)
                    await actions.showSymbol(current, request);
            }
            catch (error) {
                failed(error);
            }
            return;
        }
        mapView.response = null;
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
        if (!state.search || !trail || (forward ? !state.cursor : trail.length < 2))
            return;
        const next = forward ? [...trail, state.cursor] : trail.slice(0, -1);
        const request = ++state.request;
        const current = state.ancestors.at(-1);
        const cursor = next.at(-1) ?? "";
        const result = await api("search", { ...mapSearchArgs(scope, state.search), cursor, limit: 12 });
        if (request !== state.request)
            return;
        pageTrails.set(scope, next);
        state.items = result.items;
        state.cursor = result.next_cursor;
        setMapTree(current, result, state.search, actions);
        paintCards(actions);
        viewport.scrollTo(0, 0);
        await readEdges(actions.drawArrows);
    }
    return { showScope, changePage };
}
