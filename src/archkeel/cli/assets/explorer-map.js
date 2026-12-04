import { breakPath, button, cards, details, element, get, notice, showError, svgElement } from "./studio-dom.js";
import { known, pageTrails, state, system } from "./studio-state.js";
import { bindMapLayouts, bindMapPanes, inspector, layoutMap, mapCardWidth, mapPosition, mapRoutes, panMapTo, placeMapLabel, showMapLayoutControls, showMapPanes, structure, zoomMap } from "./explorer-map-layout.js";
import { derivedMapGroup, mapEdgeName, mapView, relationDirection, relationLabel } from "./explorer-map-view.js";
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
    const card = umlCard(item, actions, false);
    if (item.collapsed)
        card.classList.add("map-collapsed");
    if (derivedMapGroup(item) || item.kind === "component" && response.coverage?.observed_only) {
        const stereotype = card.querySelector(".uml-stereotype");
        const description = itemKind(item, true) + " · " + itemLanguage(item);
        if (stereotype)
            stereotype.textContent = description;
        card.setAttribute("aria-label", description + " · " + item.name);
    }
    const head = card.querySelector(".uml-head");
    if (!head)
        throw new Error("The map card has no heading.");
    if (item.stub) {
        card.classList.add("map-stub");
        const context = item.context?.map((node) => node.name).join(" / ");
        const scope = item.id === response.parent ? "Scope" : "Outside scope";
        head.append(element("span", context ? scope + " · " + context : scope, "map-stub-context"));
    }
    if (item.kind === "module" && item.path) {
        const name = head.querySelector(".uml-name");
        if (name)
            name.textContent = item.path.split("/").at(-1) ?? item.name;
        const path = element("span", "", "map-card-path");
        breakPath(path, item.path);
        head.append(path);
    }
    if (item.module_count !== undefined && Number.isInteger(item.module_count)) {
        const mark = element("span", item.module_count.toLocaleString() + (item.module_count === 1 ? " module" : " modules"), "map-component-meta");
        head.append(mark);
    }
    if (item.kind === "component" && item.public?.length) {
        const entry = element("span", "Public · " + item.public[0], "map-public-entry");
        entry.title = item.public[0];
        head.append(entry);
    }
    const unresolved = unknownCalls(item);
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
    title.append(element("small", itemKind(group, observed)), element("strong", group.name));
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
    cards.append(measurement);
    const heights = new Map([...elements].map(([id, card]) => [id, card.offsetHeight]));
    measurement.remove();
    for (const title of elements.values())
        if (title.classList.contains("map-group-title"))
            title.style.removeProperty("width");
    return { elements, layout: await layoutMap(response, heights, mapEdgeName, mode) };
}
function paintMapScene({ layout, elements }, response) {
    const plane = element("section", "", "map-plane");
    plane.setAttribute("aria-label", "Architecture graph");
    mapPosition(plane, 0, 0, layout.width, layout.height);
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
        const parent = owner && group.parent ? ensureContainer(group.parent) : plane;
        const section = element("section", "", "map-group " + group.kind);
        section.setAttribute("aria-label", group.name);
        section.dataset.group = id;
        section.append(elements.get(id));
        mapPosition(section, frame.left - (owner?.left ?? 0), frame.top - (owner?.top ?? 0), frame.right - frame.left, frame.bottom - frame.top);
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
        (parent ? containers.get(item.parent ?? "") ?? plane : plane).append(card);
    }
    cards.replaceChildren(plane);
    return { plane, svg, layout };
}
function openMapEvidence(edge, showEvidence) {
    const plane = mapView.scene?.plane;
    for (const link of plane?.querySelectorAll(".map-edges [data-map-edge]") ?? []) {
        if (link.getAttribute("data-map-edge") === edge.id)
            link.classList.add("map-active-edge");
    }
    return showEvidence(edge);
}
function paintMapConnections(scene, edges, showEvidence, showAggregates, animate = false) {
    const { plane, svg, layout } = scene;
    for (const edge of plane.querySelectorAll("[data-map-edge]"))
        edge.remove();
    const routes = mapRoutes(layout, edges);
    const obstacles = layout.graphNodes.filter((node) => !node.children).map(({ id, width, height }) => {
        const { x, y } = layout.positions[id];
        return { left: x, top: y, right: x + width, bottom: y + height };
    });
    const grouped = new Map();
    for (const edge of edges) {
        const key = ["import", "component_import", "import_site"].includes(edge.kind)
            ? JSON.stringify(["imports", edge.source, edge.target]) : JSON.stringify(["other", edge.id]);
        grouped.set(key, [...(grouped.get(key) ?? []), edge]);
    }
    for (const origins of grouped.values()) {
        const edge = origins[0];
        const route = routes.get(edge.id);
        if (!route)
            throw new Error("The map edge has no route: " + edge.id);
        const name = origins.length === 1 ? mapEdgeName(edge) : origins.map((origin) => `${origin.kind === "import" ? "Import (model)" : origin.kind === "component_import" ? "Import (model component)" : "Import (observed, static)"} ${origin.count ?? 1}`).join(" · ");
        const group = svgElement("g", { "data-map-edge": edge.id, "aria-label": name }, svg);
        svgElement("title", {}, group).textContent = name;
        const uncertain = edge.kind === "call" && edge.resolution !== "resolved";
        const style = uncertain ? "unknown" : edge.kind === "import_site" ? "map-static" : edge.kind === "call" ? "map-proven" : edge.resolution;
        const path = svgElement("path", { d: route.d, class: style, "marker-end": "url(#map-arrow)", "aria-hidden": "true" }, group);
        if (!uncertain && edge.kind !== "import_site" && edge.resolution === "resolved") {
            svgElement("path", { d: route.d, class: "map-pulse", pathLength: "1" }, group);
            if (animate)
                group.classList.add("map-active-edge");
        }
        const action = () => origins.length === 1
            ? openMapEvidence(edge, showEvidence) : showAggregates(origins, name);
        const hit = svgElement("path", {
            d: route.d, class: "map-edge-hit", role: "button", tabindex: 0, "aria-label": name,
        }, group);
        svgElement("title", {}, hit).textContent = name;
        hit.addEventListener("click", () => action().catch(showError));
        hit.addEventListener("keydown", (event) => {
            if (event.key !== "Enter" && event.key !== " ")
                return;
            event.preventDefault();
            action().catch(showError);
        });
        const label = button(name, action, "map-edge-label centered");
        if (uncertain)
            label.classList.add("map-unknown");
        label.title = relationDirection(edge) + " · " + name;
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
    const response = mapView.response;
    const scene = mapView.scene;
    if (!scene || !response)
        return;
    const edges = scene.layout.edges;
    const neighbors = new Set(id ? [id] : []);
    const focusedIds = new Set(focusedMapEdges(id).map((edge) => edge.id));
    const focused = edges.filter((edge) => focusedIds.has(edge.id));
    const scope = (key) => {
        for (let node = known.get(key ?? ""); node && !neighbors.has(node.id); node = known.get(node.parent ?? "")) {
            neighbors.add(node.id);
            if (node.id === response.parent)
                break;
        }
    };
    if (id) {
        neighbors.delete(id);
        scope(id);
        const below = new Set([id]);
        for (const node of [...(response.groups ?? []), ...response.items]) {
            for (let owner = node; owner && owner.id !== response.parent; owner = known.get(owner.parent ?? "")) {
                if (!below.has(owner.id))
                    continue;
                below.add(node.id);
                scope(node.id);
                break;
            }
        }
        for (const edge of focused) {
            scope(edge.source);
            scope(edge.target);
        }
    }
    for (const node of plane.querySelectorAll("[data-element], [data-group]")) {
        if (node.dataset.element)
            node.setAttribute("aria-pressed", String(node.dataset.element === selection));
        node.classList.toggle("map-dim", Boolean(id && !neighbors.has(node.dataset.element ?? node.dataset.group ?? "")));
        node.classList.toggle("map-context", id !== selection && node.dataset.element === id);
    }
    paintMapConnections(scene, edges.length <= 16 && !id ? edges : focused, showEvidence, showAggregates, Boolean(id));
}
export function showMapResponse(response, actions, prepared) {
    mapView.response = response;
    mapView.scene = null;
    for (const stub of response.stubs) {
        for (const node of stub.context ?? [])
            if (!known.has(node.id))
                known.set(node.id, node);
        known.set(stub.id, stub);
    }
    for (const item of [...response.groups, ...response.items])
        known.set(item.id, item);
    if (!prepared) {
        paintStructure(response, actions);
        paintCards(actions);
    }
    else {
        mapView.scene = paintMapScene(prepared, response);
        showMapLayoutControls(true);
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
    else if (prepared && prepared.layout.edges.length > 16) {
        notice.textContent = "Select an element to highlight its dependencies.";
    }
    if (response.edges.length) {
        notice.append(" ", button(response.edges.length.toLocaleString() + " map relations", () => actions.showRelationList(response.edges, "Map relations")));
    }
    focusMap(state.selected, actions.showEvidence, actions.showAggregates);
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
        const scene = paintMapScene(result, response);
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
