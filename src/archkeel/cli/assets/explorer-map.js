import { button, cards, details, element, get, notice, showError, svgElement } from "./studio-dom.js";
import { known, pageTrails, state, system } from "./studio-state.js";
import { bindMapLayouts, bindMapPanes, inspector, layoutMap, mapPosition, mapRoutes, panMapTo, placeMapLabel, showMapLayoutControls, showMapPanes, structure, zoomMap } from "./explorer-map-layout.js";
import { architecturePorts, mapCardWidth } from "./explorer-map-graph.js";
import { declaredSignature, derivedMapGroup, externalResources, mapDisplayCounts, mapEdgeName, mapView, originLabels, relationDirection, relationLabel } from "./explorer-map-view.js";
import { markTreeSelection, paintStructure, treeMapAnchor } from "./explorer-tree.js";
import { canOpenScope, itemKind, itemLanguage, paintCards, umlCard } from "./explorer-uml.js";
export function mapScope(item, query) {
    return !query && (["system", "part", "component", "module"].includes(item.kind) || derivedMapGroup(item));
}
export function mapSearchArgs(parent, text) {
    return mapView.response?.scope_truncated && mapView.response.parent === parent
        ? { text, parent } : { text };
}
export function setStoryLink(id) {
    const url = new URL(location.href);
    if (id)
        url.searchParams.set("story", id);
    else
        url.searchParams.delete("story");
    if (url.href !== location.href)
        history.replaceState(null, "", url);
}
export function setMapControls(active) {
    get("structure-tree").replaceChildren();
    showMapLayoutControls(false);
    get("map-modes").hidden = true;
    get("map-components").setAttribute("aria-pressed", String(mapView.mode === "components"));
    get("map-modules").setAttribute("aria-pressed", String(mapView.mode === "modules"));
    showMapPanes(active);
}
export function setMapTree(current, response, query, actions) {
    if (query)
        structure(false);
    get("structure-toggle").disabled = Boolean(query);
    paintStructure({ parent: current.id, items: query ? [] : response.items }, actions);
}
export function mapParents(item) {
    if (item.stub)
        return [system, ...(item.context ?? []), { ...item, stub: false }];
    const index = state.ancestors.findIndex((ancestor) => ancestor.id === item.id);
    if (index >= 0)
        return state.ancestors.slice(0, index + 1);
    const current = state.ancestors.at(-1)?.id ?? system.id;
    const ancestors = [];
    let owner = known.get(item.parent ?? "");
    while (owner && owner.id !== current && !state.ancestors.includes(owner) && !ancestors.includes(owner)) {
        ancestors.unshift(owner);
        owner = known.get(owner.parent ?? "");
    }
    return [...state.ancestors, ...ancestors.filter(canOpenScope), item];
}
export function unknownCalls(item, compact = false) {
    const total = item.recorded_calls;
    if (!total || !item.unresolved_calls)
        return null;
    const missing = item.unresolved_calls.toLocaleString();
    const badge = element("span", "", "map-call-count");
    badge.append(element("span", missing, "unknown"), " / " + total.toLocaleString() +
        (compact ? " unlinked" : " indexed calls unlinked"));
    badge.title = missing + " of " + total.toLocaleString() + " indexed call sites have no linked target. Counts include child scopes.";
    return badge;
}
function componentPublic(item) {
    const section = document.createDocumentFragment();
    if (item.kind === "component" && item.public?.length) {
        section.append(element("h3", "Declared public surface"));
        for (const name of item.public)
            section.append(element("p", name, "meta"));
    }
    return section;
}
export function appendSelectionNotes(item, showAggregates) {
    for (const responsibility of item.responsibilities ?? [])
        details.append(element("p", responsibility));
    details.append(componentPublic(item), mapConnections(item.id, showAggregates));
}
function mapCard(item, actions, response) {
    const card = umlCard(item, item.stub ? { ...actions, select: actions.open } : actions, false);
    if (item.kind === "part")
        card.classList.add("map-part-underlay");
    if (item.kind === "layer" && item.layer_rank !== undefined)
        card.classList.add("map-layer");
    if (item.collapsed)
        card.classList.add("map-collapsed");
    if (derivedMapGroup(item) || item.kind === "component" && response.coverage?.observed_only) {
        const stereotype = card.querySelector(".uml-stereotype");
        const description = item.kind === "layer"
            ? item.layer_rank === undefined ? "Group" : "Layer " + (item.layer_rank + 1)
            : itemKind(item, true) + " · " + itemLanguage(item);
        if (stereotype)
            stereotype.textContent = description;
        card.setAttribute("aria-label", description + " · " + item.name);
    }
    const head = card.querySelector(".uml-head");
    if (!head)
        throw new Error("The map card has no heading.");
    head.querySelector(".uml-purpose")?.remove();
    if (item.stub) {
        card.classList.add("map-stub");
        card.title = [...(item.context ?? []).map((node) => node.name), item.name].join(" / ");
        return card;
    }
    if (item.kind === "module" && item.path) {
        const name = head.querySelector(".uml-name");
        if (name)
            name.textContent = item.path.split("/").at(-1) ?? item.name;
        card.title = item.path;
    }
    if (item.module_count !== undefined && Number.isInteger(item.module_count)) {
        const mark = element("span", item.module_count.toLocaleString() + (item.module_count === 1 ? " module" : " modules"), "map-component-meta");
        head.append(mark);
    }
    const signature = declaredSignature(item);
    if (signature)
        head.append(element("span", signature, "map-signature"));
    const unresolved = item.kind === "part" ? unknownCalls(item, true) : null;
    if (unresolved)
        head.append(unresolved);
    return card;
}
function groupTitle(group, actions, observed) {
    const title = button("", () => actions.select(group), "map-group-title");
    title.dataset.element = group.id;
    title.addEventListener("dblclick", () => actions.open(group).catch(showError));
    title.addEventListener("keydown", (event) => {
        if (event.key !== "Enter")
            return;
        event.preventDefault();
        actions.open(group).catch(showError);
    });
    const kind = group.kind === "layer" && group.layer_rank === undefined ? "Group" : itemKind(group, observed);
    title.append(element("small", kind), element("strong", group.name));
    const unresolved = unknownCalls(group, true);
    if (unresolved)
        title.append(unresolved);
    return title;
}
export async function prepareMap(response, actions, mode) {
    await document.fonts.ready;
    const measurement = element("div", "", "map-plane map-measure");
    const elements = new Map([
        ...response.groups.map((group) => [group.id, groupTitle(group, actions, response.coverage?.observed_only)]),
        ...[...response.items, ...response.stubs].map((item) => [item.id, mapCard(item, actions, response)]),
    ]);
    for (const card of elements.values()) {
        card.style.width = mapCardWidth + "px";
        measurement.append(card);
    }
    const ports = architecturePorts(response);
    const markers = new Map();
    for (const port of ports) {
        const row = element("span", port.label, `map-port map-port-${port.kind} map-port-${port.side.toLowerCase()}`);
        if (port.kind === "public")
            row.classList.add("map-public-entry");
        row.title = port.label;
        row.dataset.port = port.id;
        elements.get(port.node)?.append(row);
        markers.set(port.id, row);
    }
    cards.append(measurement);
    const heights = new Map([...elements].map(([id, card]) => [id, card.offsetHeight]));
    const offsets = new Map(ports.map(({ id, node }) => {
        const row = markers.get(id).getBoundingClientRect();
        return [id, row.top + row.height / 2 - elements.get(node).getBoundingClientRect().top];
    }));
    measurement.remove();
    for (const title of elements.values())
        if (title.classList.contains("map-group-title"))
            title.style.removeProperty("width");
    return { elements, layout: await layoutMap(response, heights, mapEdgeName, mode, ports, offsets) };
}
function paintMapScene({ layout, elements }, response, actions) {
    const plane = element("section", "", "map-plane");
    plane.setAttribute("aria-label", "Architecture graph");
    plane.dataset.fitHeight = String(layout.fitHeight);
    mapPosition(plane, 0, 0, layout.width, layout.height);
    const scope = state.ancestors.at(-1);
    const component = state.ancestors.slice().reverse().find((item) => item.kind === "component");
    const underlay = element("section", "", "map-scope-underlay");
    underlay.dataset.scopeKind = component?.kind ?? scope?.kind ?? "system";
    underlay.append(element("h2", response.parent === "system" ? "Application" : component?.name ?? scope?.name ?? response.parent));
    mapPosition(underlay, 0, 0, layout.underlay.width);
    underlay.style.height = layout.underlay.height + "px";
    plane.append(underlay);
    if (layout.external) {
        const { left, right, top, bottom } = layout.external;
        const resources = externalResources(response);
        const margin = element("aside", "", "map-external");
        margin.append(element("h3", "External resources · " + resources.size));
        const list = element("div", "", "map-external-list");
        for (const [id, edges] of resources) {
            const name = edges[0].target_name ?? id;
            const entry = button(name, () => actions.showRelationList(edges, name), "map-external-resource");
            entry.title = name;
            list.append(entry);
        }
        margin.append(list);
        mapPosition(margin, left, top, right - left);
        margin.style.height = bottom - top + "px";
        plane.append(margin);
    }
    if (layout.margin) {
        const { left, right, top, bottom } = layout.margin;
        const margin = element("div", "Outside scope · " + response.stubs.length, "map-boundary");
        mapPosition(margin, left, top, right - left);
        margin.style.height = bottom - top + "px";
        plane.append(margin);
    }
    const svg = svgElement("svg", { class: "map-edges", width: layout.width, height: layout.height }, plane);
    const marker = svgElement("marker", {
        id: "map-arrow", viewBox: "0 0 13 11", refX: "13", refY: "5.5", markerWidth: "13",
        markerHeight: "11", markerUnits: "userSpaceOnUse", orient: "auto",
    }, svgElement("defs", {}, svg));
    svgElement("path", { d: "M0 0 L13 5.5 L0 11 Z" }, marker);
    const containers = new Map();
    const ensureContainer = (id) => {
        const existing = containers.get(id);
        if (existing)
            return existing;
        const group = known.get(id);
        if (!group)
            throw new Error("The map group is missing: " + id);
        const frame = layout.frames["node:" + id];
        const owner = layout.frames["node:" + group.parent];
        const parent = owner && group.parent ? ensureContainer(group.parent) : underlay;
        const kind = group.kind === "layer" && group.layer_rank === undefined ? "navigation-group" : group.kind;
        const section = element("section", "", "map-group " + kind);
        section.setAttribute("aria-label", group.name);
        section.dataset.group = id;
        section.append(elements.get(id));
        mapPosition(section, frame.left - (owner?.left ?? 0), frame.top - (owner?.top ?? 0), frame.right - frame.left, frame.bottom - frame.top);
        section.style.height = frame.bottom - frame.top + "px";
        parent.append(section);
        containers.set(id, section);
        return section;
    };
    for (const group of response.groups ?? [])
        ensureContainer(group.id);
    const sizes = new Map(layout.graphNodes.map((node) => [node.id, node]));
    for (const item of [...response.items, ...response.stubs]) {
        const at = layout.positions["node:" + item.id];
        const parent = item.stub ? undefined : layout.frames["node:" + item.parent];
        const card = elements.get(item.id);
        const size = sizes.get("node:" + item.id);
        if (!size)
            throw new Error("The map item has no size: " + item.id);
        mapPosition(card, at.x - (parent?.left ?? 0), at.y - (parent?.top ?? 0), size.width);
        card.style.minHeight = size.height + "px";
        (item.stub ? plane : parent ? containers.get(item.parent ?? "") ?? underlay : underlay).append(card);
    }
    cards.replaceChildren(plane);
    return { plane, svg, layout, shown: new Set() };
}
function openMapEvidence(edge, showEvidence) {
    const plane = mapView.scene?.plane;
    for (const link of plane?.querySelectorAll(".map-edges [data-map-edge]") ?? []) {
        if (link.getAttribute("data-map-edge") === edge.id)
            link.classList.add("map-active-edge");
    }
    return showEvidence(edge);
}
function paintMapConnections(scene, showEvidence, showAggregates, focused) {
    const { plane, svg, layout, shown } = scene;
    for (const edge of plane.querySelectorAll("[data-map-edge]"))
        edge.remove();
    shown.clear();
    const obstacles = layout.graphNodes.filter((node) => !node.children).map(({ id, width, height }) => {
        const { x, y } = layout.positions[id];
        return { left: x, top: y, right: x + width, bottom: y + height };
    });
    for (const [id, frame] of Object.entries(layout.frames)) {
        obstacles.push({ ...frame, bottom: frame.top + (layout.heights.get(id.slice(5)) ?? 35) });
    }
    const grouped = new Map();
    for (const edge of layout.edges) {
        const key = ["import", "import_site"].includes(edge.kind)
            ? JSON.stringify(["imports", edge.source, edge.target]) : JSON.stringify(["other", edge.id]);
        grouped.set(key, [...(grouped.get(key) ?? []), edge]);
    }
    const ordered = [...grouped.values()].sort(([a], [b]) => Number(focused.has(b.id)) - Number(focused.has(a.id))
        || Number(layout.portRoutes.has(b.id) || layout.boundTargets.has(b.id))
            - Number(layout.portRoutes.has(a.id) || layout.boundTargets.has(a.id))
        || Number(layout.guides.has(b.id)) - Number(layout.guides.has(a.id))
        || Number(b.origin === "declared") - Number(a.origin === "declared")
        || (b.count ?? 1) - (a.count ?? 1) || a.id.localeCompare(b.id));
    const margin = layout.margin;
    const inside = ordered.filter(([edge]) => edge.scope_class === "internal")
        .slice(0, Object.keys(layout.frames).length ? 14 : 24);
    const boundary = ordered.filter(([edge]) => edge.scope_class === "boundary"
        && (!margin || [edge.source, edge.target].every((id) => (layout.positions["node:" + id]?.y ?? 0) <= layout.fitHeight + 260 || focused.has(edge.id))))
        .slice(0, 10);
    const visible = [...inside, ...boundary];
    const routes = mapRoutes(layout, visible.map(([edge]) => edge));
    for (const origins of visible) {
        const edge = origins[0];
        for (const origin of origins)
            shown.add(origin.id);
        const route = routes.get(edge.id);
        if (!route)
            throw new Error("The map edge has no route: " + edge.id);
        const name = origins.length === 1 ? mapEdgeName(edge) : origins.map((origin) => `${origin.kind === "import" ? "Import (model)" : "Import (observed, static)"} ${origin.count ?? 1}`).join(" · ");
        const active = origins.some((origin) => focused.has(origin.id));
        const group = svgElement("g", {
            "data-map-edge": edge.id, "aria-label": name, class: active ? "map-active-edge" : "",
            "data-scope-class": edge.scope_class,
            "data-named-port": String(layout.portRoutes.has(edge.id) || layout.boundTargets.has(edge.id)),
        }, svg);
        svgElement("title", {}, group).textContent = `${originLabels[edge.origin]} · ${name}`;
        const style = "origin-" + edge.origin + (edge.kind === "import_site" ? " map-static" : "");
        const path = svgElement("path", { d: route.d, class: style, "marker-end": "url(#map-arrow)", "aria-hidden": "true" }, group);
        if (active)
            svgElement("path", { d: route.d, class: "map-pulse", pathLength: "1", "aria-hidden": "true" }, group);
        const action = () => origins.length === 1
            ? openMapEvidence(edge, showEvidence) : showAggregates(origins, name);
        const description = relationDirection(edge) + " · " + (origins.length === 1 ? relationLabel(edge) : name);
        const hit = svgElement("path", {
            d: route.d, class: "map-edge-hit", role: "button", tabindex: 0, "aria-label": description,
        }, group);
        svgElement("title", {}, hit).textContent = description;
        hit.addEventListener("click", () => action().catch(showError));
        hit.addEventListener("keydown", (event) => {
            if (event.key !== "Enter" && event.key !== " ")
                return;
            event.preventDefault();
            action().catch(showError);
        });
        if (visible.length > 16 && !active)
            continue;
        const label = button(name, action, "map-edge-label centered");
        label.title = description;
        label.setAttribute("aria-label", name + " · " + label.title);
        label.dataset.mapEdge = edge.id;
        plane.append(label);
        placeMapLabel(path, label, obstacles);
    }
}
function mapContains(scope, endpoint) {
    const visited = new Set();
    for (let id = endpoint; id && !visited.has(id); id = known.get(id)?.parent) {
        if (scope === id)
            return true;
        visited.add(id);
    }
    return false;
}
function focusedMapEdges(id) {
    if (!id)
        return [];
    return (mapView.response?.edges ?? [])
        .filter((edge) => edge.source === id || edge.target === id
        || mapContains(id, edge.source) !== mapContains(id, edge.target))
        .sort((a, b) => (b.count ?? 1) - (a.count ?? 1));
}
function mapConnections(id, showAggregates) {
    const section = element("section", "");
    const edges = cards.querySelector(".map-plane") ? focusedMapEdges(id) : [];
    if (!edges.length)
        return section;
    section.append(element("h3", "On this map"));
    const groups = new Map();
    for (const edge of edges) {
        const direction = mapContains(id, edge.source) ? "Outgoing" : "Incoming";
        const key = direction + " " + relationLabel(edge);
        groups.set(key, [...(groups.get(key) ?? []), edge]);
    }
    for (const [name, relations] of groups) {
        const count = relations.reduce((total, edge) => total + (edge.count ?? 1), 0);
        section.append(button(name + " × " + count.toLocaleString(), () => showAggregates(relations, name), "detail-btn"));
    }
    return section;
}
export function focusMap(id, showEvidence, showAggregates) {
    markTreeSelection(id);
    const plane = cards.querySelector(".map-plane");
    if (!plane)
        return;
    const selection = id;
    id = treeMapAnchor(id)?.dataset.element ?? null;
    const scene = mapView.scene;
    if (!scene)
        return;
    const focusedIds = new Set(focusedMapEdges(id).map((edge) => edge.id));
    for (const node of plane.querySelectorAll("[data-element], [data-group]")) {
        if (node.dataset.element)
            node.setAttribute("aria-pressed", String(node.dataset.element === selection));
        node.classList.toggle("map-context", id !== selection && node.dataset.element === id);
    }
    paintMapConnections(scene, showEvidence, showAggregates, focusedIds);
    const summary = notice.querySelector(".map-summary");
    if (summary && mapView.response)
        summary.textContent = mapSummary(mapView.response);
}
function mapSummary(response) {
    const scene = mapView.scene;
    const counts = Object.values(mapDisplayCounts(response, scene?.shown ?? new Set()));
    const sum = (field) => counts.reduce((total, entry) => total + entry[field], 0).toLocaleString();
    const lines = scene?.svg.querySelectorAll("g[data-map-edge]").length ?? 0;
    return `${lines.toLocaleString()} ${lines === 1 ? "line" : "lines"} · ${sum("underlying")} underlying · ${sum("not_drawn")} not drawn`;
}
export function showMapResponse(response, actions, prepared) {
    mapView.response = response;
    mapView.scene = null;
    for (const stub of response.stubs) {
        for (const node of stub.context ?? [])
            if (!known.has(node.id))
                known.set(node.id, node);
        if (!known.has(stub.id))
            known.set(stub.id, stub);
    }
    for (const item of [...response.groups, ...response.items])
        known.set(item.id, item);
    if (!prepared) {
        paintStructure(response, actions);
        paintCards(actions);
    }
    else {
        mapView.scene = paintMapScene(prepared, response, actions);
        showMapLayoutControls(!response.groups.some((group) => group.layer_rank !== undefined));
        paintStructure(response, actions);
    }
    get("structure-toggle").disabled = false;
    get("inspector-toggle").disabled = false;
    if (response.scope_truncated && response.module_total != null) {
        notice.textContent = response.module_total.toLocaleString() + " indexed modules · Search this scope to find any module.";
    }
    else if (response.module_overview && response.module_total != null) {
        notice.textContent = response.module_total.toLocaleString() + " indexed modules · Open a group to explore its contents.";
    }
    focusMap(state.selected, actions.showEvidence, actions.showAggregates);
    if (response.edges.length) {
        notice.append(" ", button(mapSummary(response), () => actions.showRelationList(response.edges, "Map relations", response, mapView.scene?.shown), "map-summary"));
    }
    const legend = element("span", "", "map-legend");
    legend.append(element("span", "Underlay", "legend-underlay"), element("span", "Public interface", "legend-port"), element("span", "Dependency", "legend-dependency"));
    if (response.edges.length)
        for (const [origin, text] of Object.entries(originLabels)) {
            legend.append(element("span", text, "origin-" + origin));
        }
    notice.append(legend);
    zoomMap(0);
}
export function bindMap(actions, showScope) {
    let layoutSwitch = 0;
    bindMapLayouts(async (mode, previousMode, commitLayout) => {
        const previous = mapView.scene;
        if (!previous?.plane.isConnected)
            return;
        const ticket = ++layoutSwitch;
        if (mode === previousMode)
            return;
        const request = state.request;
        const response = mapView.response;
        if (!response)
            return;
        const result = await prepareMap(response, actions, mode);
        if (ticket !== layoutSwitch || previous !== mapView.scene || request !== state.request)
            return;
        const active = [...previous.plane.querySelectorAll(".map-active-edge")].map((edge) => edge.getAttribute("data-map-edge"));
        const scene = paintMapScene(result, response, actions);
        mapView.scene = scene;
        commitLayout();
        focusMap(state.selected, actions.showEvidence, actions.showAggregates);
        for (const link of scene.plane.querySelectorAll(".map-edges [data-map-edge]")) {
            if (active.includes(link.getAttribute("data-map-edge")))
                link.classList.add("map-active-edge");
        }
        zoomMap(0);
        panMapTo(treeMapAnchor(state.selected));
    });
    bindMapPanes();
    for (const mode of ["components", "modules"]) {
        get("map-" + mode).addEventListener("click", () => {
            if (mapView.mode === mode)
                return;
            mapView.mode = mode;
            pageTrails.delete(state.ancestors.at(-1)?.id ?? system.id);
            showScope(state.ancestors).catch(showError);
        });
    }
    cards.addEventListener("click", (event) => {
        if (event.target instanceof Element && !event.target.closest("button, a, [role=button]") && event.target.closest(".map-plane")) {
            state.selected = null;
            for (const node of cards.querySelectorAll("[data-element]"))
                node.setAttribute("aria-pressed", "false");
            focusMap(null, actions.showEvidence, actions.showAggregates);
            inspector(false);
        }
    });
}
