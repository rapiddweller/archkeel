import { api, fetchSource } from "./studio-api.js";
import { state, label, known } from "./studio-state.js";
import { breakPath, get, element, button, canvas, cards, details, notice, selectionHeading, showError } from "./studio-dom.js";
import { focusMap, mapParents, appendSelectionNotes, unknownCalls } from "./explorer-map.js";
import { declaredSignature, derivedMapGroup, mapDisplayCounts, mapEdgeName, mapView, originLabels, relationDirection, relationLabel, scopeLabels } from "./explorer-map-view.js";
import { inspector } from "./explorer-map-layout.js";
import { canOpenScope, itemKind } from "./explorer-uml.js";
import { hasVerdicts, isTarget } from "./explorer-artifact.js";
const entryKinds = {
    python_script: "Python script", python_gui_script: "Python GUI script", python_main_module: "Python __main__ module",
    cargo_bin: "Cargo binary", package_bin: "package.json bin", package_main: "package.json main",
};
export function entryPointNotes(label, found) {
    details.append(element("h3", label + " · Entry points"));
    if (!found) {
        details.append(element("p", "Unknown: this scan reads no entry points for the language."));
        return;
    }
    for (const entry of found.entries) {
        const proof = entry.evidence.path + (entry.evidence.key ? " · " + entry.evidence.key : "");
        const target = entry.target ? " → " + entry.target : "";
        details.append(element("p", (entryKinds[entry.kind] ?? entry.kind) + " " + entry.name + target + " · " + entry.basis + " · " + proof));
    }
    for (const reason of found.unread)
        details.append(element("p", "Unknown, not read: " + reason));
    if (!found.entries.length && !found.unread.length)
        details.append(element("p", "None found in the manifests and default files that the scan reads. Other forms are not read."));
}
export function updateOverview({ coverage: published }) {
    const coverage = published ?? {};
    const displayNames = { python: "Python", rust: "Rust", dart: "Dart", typescript: "TypeScript", javascript: "JavaScript" };
    const languages = new Set((coverage.parts ?? []).flatMap((part) => part.language ? [part.language] : []).filter(Boolean));
    const facts = [...languages].sort().map((language) => displayNames[language] ?? language);
    const summary = [coverage.observed_only ? "Discovery" : "", facts.join(", ")].filter(Boolean);
    for (const [key, noun] of [["components", coverage.observed_only ? "layout group" : "component"], ["modules", "module"]]) {
        const count = coverage.total?.[key];
        if (typeof count === "number")
            summary.push(count.toLocaleString() + " " + noun + (count === 1 ? "" : "s"));
    }
    get("overview").textContent = summary.join(" · ");
    const hideChecks = Boolean(coverage.observed_only) || !hasVerdicts();
    get("native-report").hidden = hideChecks;
    get("rule-verdicts").hidden = hideChecks;
    if (isTarget())
        return;
    if (coverage.observed_only)
        details.append(element("p", "Observed structure grouped by layout."));
    if (coverage.truncated)
        details.append(element("p", "The snapshot retains a limited topology."));
    else if (coverage.complete === false)
        details.append(element("p", "The snapshot covers part of the system."));
    for (const part of coverage.parts ?? []) {
        if (part.facts?.calls == null)
            details.append(element("p", (part.part || part.language || "Scan") + " · Call analysis unavailable."));
        else if (part.language === "rust")
            details.append(element("p", "Rust · Direct calls to local functions."));
        if (part.files_indexed == null)
            continue;
        const counts = [part.files_indexed + " indexed files"];
        if (part.files_with_symbols != null)
            counts.push(part.files_with_symbols + " with symbol records");
        if (part.files_with_calls != null)
            counts.push(part.files_with_calls + " with call records");
        details.append(element("p", (part.part || part.language || "Scan") + " · " + counts.join(" · ")));
    }
    const imports = coverage.external_imports;
    if (imports?.packages.length) {
        const remaining = imports.total - imports.packages.length;
        const names = imports.packages.join(", ") + (remaining ? " · " + remaining.toLocaleString() + " more" : "");
        details.append(element("h3", "Observed external imports"), element("p", names));
    }
}
export function breadcrumbs(showScope, chain, activeScope = state.ancestors.at(-1)?.id) {
    const nav = get("breadcrumbs");
    nav.replaceChildren();
    chain.forEach((item, index) => {
        if (index > 0)
            nav.append(element("span", "/", "muted"));
        if (index === chain.length - 1 && item.id === activeScope) {
            const name = item.display_name ?? item.name;
            const current = element("strong", name, undefined, name);
            current.setAttribute("aria-current", "page");
            nav.append(current);
        }
        else {
            const name = item.display_name ?? item.name;
            nav.append(button(name, () => showScope(chain.slice(0, index + 1)), undefined, name));
        }
    });
}
export async function readEdges(drawArrows) {
    const displayed = state.items;
    const visible = new Set(displayed.map((item) => item.id));
    const edges = new Map();
    const replies = await Promise.all(displayed.map((item) => api("relations", { element: item.id, direction: "out", limit: 80 })));
    if (displayed !== state.items)
        return;
    for (const reply of replies) {
        for (const edge of reply.items)
            if (edge.target && visible.has(edge.target))
                edges.set(edge.id, edge);
    }
    state.edges = [...edges.values()];
    drawArrows();
    if (replies.some((reply) => reply.next_cursor)) {
        notice.textContent = "Some dependencies exceed the canvas limit. Select an element to browse its connections.";
    }
}
export function createExplorer({ showScope, stopStoryPlayback, reopenStory, showStory, storyChat }) {
    function drawArrows() {
        const layer = get("arrows").querySelector("g");
        layer.replaceChildren();
        const rect = canvas.getBoundingClientRect();
        const scale = rect.width / canvas.offsetWidth || 1;
        const nodeRects = new Map(Array.from(cards.querySelectorAll("[data-element]"), (card) => [card.dataset.element, card.getBoundingClientRect()]));
        for (const edge of state.edges) {
            const a = nodeRects.get(edge.source);
            const b = edge.target ? nodeRects.get(edge.target) : undefined;
            if (!a || !b || a === b)
                continue;
            const sameRow = Math.abs(a.top - b.top) < 5;
            const right = a.left < b.left;
            const down = a.top < b.top;
            const blocked = sameRow && [...nodeRects.values()].some((box) => Math.abs(a.top - box.top) < 5 &&
                box.left > Math.min(a.left, b.left) && box.left < Math.max(a.left, b.left));
            const adjacent = sameRow && !blocked;
            const x1 = ((adjacent ? (right ? a.right : a.left) : (a.left + a.right) / 2) - rect.left) / scale;
            const x2 = ((adjacent ? (right ? b.left : b.right) : (b.left + b.right) / 2) - rect.left) / scale;
            const y1 = ((sameRow ? (blocked ? a.top : (a.top + a.bottom) / 2) : (down ? a.bottom : a.top)) - rect.top) / scale;
            const y2 = ((sameRow ? (blocked ? b.top : (b.top + b.bottom) / 2) : (down ? b.top : b.bottom)) - rect.top) / scale;
            const midY = blocked ? Math.min(y1, y2) - 12 : (y1 + y2) / 2;
            const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
            let route = `M ${x1} ${y1} C ${x1} ${midY} ${x2} ${midY} ${x2} ${y2}`;
            if (adjacent)
                route = `M ${x1} ${y1} L ${x2} ${y2}`;
            if (blocked)
                route = `M ${x1} ${y1} V ${midY} H ${x2} V ${y2}`;
            path.setAttribute("d", route);
            if (edge.resolution === "declared")
                path.classList.add("declared");
            if (["unresolved", "candidate"].includes(edge.resolution) || (edge.kind === "call" && edge.resolution !== "resolved"))
                path.classList.add("unknown");
            path.setAttribute("marker-end", "url(#arrow)");
            const title = document.createElementNS("http://www.w3.org/2000/svg", "title");
            title.textContent = label(edge.source) + " → " + label(edge.target ?? "Unresolved target") + " · " + relationLabel(edge);
            path.append(title);
            const hit = document.createElementNS("http://www.w3.org/2000/svg", "path");
            hit.setAttribute("d", route);
            hit.classList.add("edge-hit");
            hit.addEventListener("click", () => showEvidence(edge).catch(showError));
            layer.append(path, hit);
        }
    }
    async function open(item, ancestors = state.ancestors) {
        if (canOpenScope(item)) {
            await showScope(mapParents(item, ancestors));
        }
        else if (item.source) {
            await showSource(item.source, undefined, ancestors);
        }
    }
    async function select(item, active, targetMap = mapView.response, scope = state.ancestors) {
        const request = active ? state.request : ++state.request;
        if (!isTarget())
            state.selected = item.id;
        if (get("map").getAttribute("aria-pressed") !== "true")
            inspector(true);
        focusMap(item.id);
        for (const card of cards.querySelectorAll("[data-element]")) {
            card.setAttribute("aria-pressed", String(card.dataset.element === item.id));
        }
        const group = ["component", "layer", "directory", "file_group"].includes(item.kind);
        const kind = itemKind(item, targetMap?.coverage?.observed_only);
        selectionHeading(item.display_name ?? item.name, group ? kind + " · includes descendants" : kind);
        details.append(element("p", `Identity: ${item.id}`, "meta"));
        if (item.display_name !== undefined && item.display_name !== item.name) {
            details.append(element("p", `Published name: ${item.name}`, "meta"));
        }
        const signature = declaredSignature(item);
        if (signature)
            details.append(element("p", signature, "meta"));
        const coverage = isTarget() ? undefined : targetMap?.coverage;
        const coverageNote = coverage?.complete === true && !coverage.truncated
            ? "Topology complete within the scan scope." : "Snapshot coverage incomplete or unknown; connections may be missing.";
        if (!isTarget())
            details.append(element("p", coverageNote, "meta"));
        if (item.path)
            details.append(breakPath(element("p", "", "meta"), item.path));
        const parts = (coverage?.parts ?? []).filter(part => !item.language || part.language === item.language);
        const callsUnavailable = parts.length > 0 && parts.every(part => part.facts?.calls == null);
        if (callsUnavailable)
            details.append(element("p", "Call analysis unavailable.", "meta"));
        else if (item.language === "rust")
            details.append(element("p", "Direct calls to local functions", "meta"));
        const unresolved = unknownCalls(item);
        if (unresolved) {
            details.append(element("p", unresolved.title), button("Inspect unlinked calls", () => openCalls(), "detail-btn"));
        }
        else if (item.recorded_calls === null) {
            details.append(element("p", "Calls: —", "meta", "not measured: Target has no source verification"));
        }
        else if (!callsUnavailable && Number.isInteger(item.recorded_calls))
            details.append(element("p", item.recorded_calls ? item.recorded_calls.toLocaleString() + " calls have a resolved target." : "No call sites recorded in this scope.", "meta"));
        async function openCalls(cursor = "", view = ++state.view) {
            const result = await api("relations", { element: item.id, scope: "unlinked_calls", cursor, limit: 30 });
            if ((active ? !active() : state.request !== request) || state.view !== view)
                return;
            if (!cursor) {
                selectionHeading(item.name, "Unlinked call sites");
                view = state.view;
            }
            for (const edge of result.items) {
                const site = edge.evidence?.[0];
                const link = button("", () => showEvidence(edge), "detail-btn call-site");
                link.append(element("strong", edge.expression ?? "Call"));
                if (site)
                    link.append(breakPath(element("span", "", "meta"), site.path + ":" + site.line));
                if (edge.reason)
                    link.append(element("small", edge.reason));
                details.append(link);
            }
            if (result.next_cursor) {
                const more = button("More call sites", () => { more.remove(); return openCalls(result.next_cursor, view); }, "detail-btn");
                details.append(more);
            }
        }
        if (canOpenScope(item)) {
            details.append(button("Open " + item.kind, () => open(item), "detail-btn"));
        }
        if (item.source)
            details.append(button("Open source", () => showSource(item.source, undefined, scope), "detail-btn"));
        appendSelectionNotes(item, showAggregates);
        if (derivedMapGroup(item))
            return;
        if (!isTarget())
            details.append(storyChat(item.id));
        details.append(element("h3", "Connections"));
        const overviewView = state.view;
        async function load(cursor = "") {
            const result = await api("relations", { element: item.id, limit: 30, cursor });
            if ((active ? !active() : state.request !== request) || state.view !== overviewView)
                return;
            for (const edge of result.items) {
                const endpoints = relationDirection(edge);
                const text = endpoints + " · " + relationLabel(edge);
                const link = button(text, () => showEvidence(edge), edge.kind === "call" && edge.resolution !== "resolved" ? "detail-btn unknown" : "detail-btn");
                details.append(breakPath(link, text));
            }
            if (!cursor && !result.items.length)
                details.append(element("p", "No indexed connections."));
            if (result.next_cursor) {
                const more = button("More connections", async () => {
                    more.remove();
                    await load(result.next_cursor);
                }, "detail-btn");
                details.append(more);
            }
        }
        await load();
    }
    function appendRelation(relation, backScope = state.ancestors) {
        const text = relationDirection(relation) + " · " + relationLabel(relation);
        const link = button(text, () => showEvidence(relation, backScope), "detail-btn");
        details.append(breakPath(link, text));
        const target = relation.target ? known.get(relation.target) : undefined;
        const signature = target && declaredSignature(target);
        if (signature)
            details.append(element("p", signature, "meta"));
        if (relation.evidence_ids?.length)
            details.append(element("p", relation.evidence_ids.join(", "), "meta"));
    }
    function showRelationList(edges, title, scope, shown, backScope = state.ancestors) {
        ++state.request;
        inspector(true);
        selectionHeading(title, "Relations");
        if (scope && shown) {
            const counts = mapDisplayCounts(scope, shown);
            const classes = ["internal", "boundary", "external", "untargeted"];
            for (const kind of classes) {
                const { drawn, underlying, not_drawn } = counts[kind];
                if (!underlying)
                    continue;
                const section = element("details", "");
                const label = `${scopeLabels[kind]}: ${drawn.toLocaleString()} shown records · ${underlying.toLocaleString()} underlying · ${not_drawn.toLocaleString()} not drawn`;
                section.append(element("summary", label));
                if (kind === "internal" || kind === "boundary") {
                    section.append(element("p", "Select a tile to see its connections."));
                }
                for (const edge of scope.edges.filter((edge) => edge.scope_class === kind)) {
                    const text = `${originLabels[edge.origin]} · ${edge.resolution} · ${shown.has(edge.id) ? "Shown" : "Not drawn"} · ${mapEdgeName(edge)}`;
                    section.append(breakPath(button("", () => showEvidence(edge, backScope), "detail-btn"), text));
                }
                details.append(section);
            }
        }
        else
            for (const edge of edges)
                appendRelation(edge, backScope);
        details.focus({ preventScroll: true });
    }
    async function showAggregates(edges, title, backScope = state.ancestors) {
        const request = ++state.request;
        inspector(true);
        selectionHeading(title, "Relations");
        for (const edge of edges) {
            if (!edge.aggregate_id) {
                appendRelation(edge, backScope);
                continue;
            }
            let cursor = "";
            do {
                const result = await api("relations", { aggregate: edge.aggregate_id, limit: 200, cursor });
                if (request !== state.request)
                    return;
                if (!cursor && result.total !== undefined && result.count !== undefined && result.total !== result.count) {
                    details.append(element("p", result.total + " relations · " + result.count + (edge.kind === "import" ? " recorded imports" : " recorded sites"), "meta"));
                }
                if (!cursor)
                    for (const origin of result.origin_counts) {
                        const label = [origin.part, origin.source_kind, origin.kind].filter(Boolean).join(" · ");
                        details.append(element("p", label + " · " + origin.total + " relations · " + origin.count + " recorded", "meta"));
                    }
                for (const relation of result.items)
                    appendRelation(relation, backScope);
                cursor = result.next_cursor;
            } while (cursor);
        }
        details.focus({ preventScroll: true });
    }
    async function showEvidence(edge, backScope = state.ancestors) {
        if (edge.aggregate && edge.aggregate_id)
            return showAggregates([edge], relationDirection(edge), backScope);
        const request = ++state.request;
        inspector(true);
        const result = await api("evidence", { relation: edge.id, limit: 30 });
        if (request !== state.request)
            return;
        const relation = result.relation;
        selectionHeading(relation.declaration ? (relation.expression ?? relation.declaration) : relationDirection(edge), relationLabel(relation));
        if (relation.kind === "requires") {
            const through = relation.through?.length ? "Published port names: " + relation.through.join(", ")
                : "No named port is published for this dependency.";
            details.append(element("p", through, "meta"));
        }
        details.append(element("h3", relation.declaration ? "Possible declaration" : "Dependency evidence"));
        if (relation.title)
            details.append(element("p", relation.title));
        if (relation.declaration)
            details.append(breakPath(element("p", "", "meta"), relation.declaration));
        else if (relation.expression)
            details.append(element("p", relation.expression, "meta"));
        if (relation.reason)
            details.append(element("p", relation.reason, "unknown"));
        if (relation.kind === "call") {
            details.append(button("Follow call in Story", () => {
                const existing = state.hops.findIndex((step) => "id" in step && step.id === relation.id);
                return showStory(relation.id, existing);
            }, "detail-btn"));
        }
        if (relation.rationale)
            details.append(element("p", relation.rationale));
        if (relation.schema)
            details.append(element("p", relation.schema, "meta"));
        if (!relation.declaration && result.total !== undefined)
            details.append(element("p", result.total + " indexed source locations"));
        if (result.evidence_truncated)
            details.append(element("p", "Some source locations were not retained.", "unknown"));
        async function appendEvidence(page) {
            if (!page.items.length && !page.next_cursor)
                details.append(element("p", "This relation has no indexed source location."));
            for (const item of page.items) {
                const role = item.role === "call_site" ? "Call site · " : item.role === "declaration" ? "Declaration · " : "";
                const text = role + item.path + ":" + item.line;
                const link = button(text, () => showSource(item.reference, undefined, backScope), "detail-btn");
                details.append(breakPath(link, text));
            }
            if (page.next_cursor) {
                const more = button("More source locations", async () => {
                    const next = await api("evidence", { relation: edge.id, limit: 30, cursor: page.next_cursor });
                    if (request !== state.request)
                        return;
                    more.remove();
                    await appendEvidence(next);
                }, "detail-btn");
                details.append(more);
            }
        }
        await appendEvidence(result);
        details.focus({ preventScroll: true });
    }
    async function showSource(reference, start, backScope = state.ancestors) {
        const request = ++state.request;
        stopStoryPlayback();
        const result = await fetchSource(reference, 32, start);
        if (request !== state.request)
            return;
        state.edges = [];
        inspector(true);
        drawArrows();
        const source = element("article", "", "source");
        source.append(element("h2", result.path));
        if (result.truncated_lines === null) {
            source.append(element("p", "Source truncation is unknown.", "unknown"));
        }
        const code = element("pre", "");
        for (const [index, line] of result.lines.entries()) {
            const number = result.start + index;
            const row = element("div", String(number).padStart(4) + "  ", number === result.line ? "marked" : "");
            if (result.truncated_lines?.includes(number)) {
                row.append(element("span", "[Line truncated]  ", "unknown"));
            }
            row.append(line);
            code.append(row);
        }
        source.append(code);
        if (result.start > 1) {
            source.append(button("Previous lines", () => showSource(reference, Math.max(1, result.start - 32), backScope)));
        }
        if (result.lines.length === 32) {
            source.append(button("Next lines", () => showSource(reference, result.start + 32, backScope)));
        }
        cards.replaceChildren(source);
        get("previous").hidden = get("more").hidden = true;
        selectionHeading(result.path, "Source");
        details.append(element("p", "Lines from the indexed source reference."));
        const step = state.hops[state.storyIndex];
        if (step && get("story").getAttribute("aria-pressed") === "true") {
            get("story-controls").hidden = true;
            details.append(button("Back to Story", reopenStory, "detail-btn"));
            get("breadcrumbs").replaceChildren(button("Story", reopenStory), element("span", "/", "muted"), element("strong", "Source"));
        }
        else {
            details.append(button("Back to scope", () => showScope(backScope), "detail-btn"));
        }
    }
    async function showSymbol(item, request) {
        const signature = declaredSignature(item);
        if (signature)
            details.append(element("p", signature, "meta"));
        const edges = mapView.response?.edges.filter((edge) => edge.source === item.id || edge.target === item.id) ?? [];
        if (edges.length)
            details.append(button("Symbol relations · " + edges.length, () => showRelationList(edges, item.name), "detail-btn"));
        details.append(element("h3", "Declaration evidence"));
        const evidence = item.declaration_evidence ?? [];
        for (const site of evidence) {
            const text = site.path + ":" + site.line + " · " + site.evidence_id;
            details.append(breakPath(button("", () => showSource(site.reference), "detail-btn"), text));
        }
        if ((item.evidence_ids?.length ?? 0) > evidence.length && item.declaration_evidence) {
            details.append(element("p", "Some declaration evidence locations are missing.", "unknown"));
        }
        if (!item.source) {
            details.append(element("p", "No source location recorded for this declaration."));
            return;
        }
        details.append(element("h3", "Signature in source"));
        const preview = element("pre", "Loading source…", "symbol-source");
        details.append(preview);
        try {
            const { lines, start, line, truncated_lines } = await fetchSource(item.source, 16);
            if (request !== state.request)
                return;
            if (truncated_lines === null)
                preview.before(element("p", "Source truncation is unknown.", "unknown"));
            preview.textContent = lines.slice(line - start).map((text, index) => (truncated_lines?.includes(line + index) ? "[Line truncated] " : "") + text).join("\n");
        }
        catch (error) {
            if (request !== state.request)
                return;
            preview.replaceWith(element("p", error instanceof Error ? error.message : "Source is unavailable."));
        }
    }
    return { drawArrows, open, select, showEvidence, showAggregates, showSource, showRelationList, showSymbol };
}
export async function showRules(cursor = "") {
    const panel = get("rule-verdicts");
    if (panel.hasAttribute("aria-busy"))
        return;
    panel.setAttribute("aria-busy", "true");
    try {
        const result = await api("rules", { cursor });
        const summary = get("rule-summary");
        summary.textContent = `Historical: ${result.verdict.label} · ${result.freshness}`;
        if (result.verdict.reason)
            summary.append(" · " + result.verdict.reason);
        const list = get("rule-rows");
        if (!cursor)
            list.replaceChildren();
        for (const row of result.items) {
            const item = element("li", `${row.rule}: ${row.label}`);
            if (row.reason)
                item.append(" · " + row.reason);
            list.append(item);
        }
        const next = result.next_cursor;
        get("rule-more").replaceChildren(...(next ? [button("More rules", () => showRules(next))] : []));
    }
    finally {
        panel.removeAttribute("aria-busy");
    }
}
