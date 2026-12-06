import { fetchAggregate, fetchEvidence, fetchSource } from "./studio-api.js";
import { breakPath, button, cards, details, element, get, selectionHeading } from "./studio-dom.js";
import { known, state } from "./studio-state.js";
function declaredSignature(item) {
    if (item.kind !== "function" && item.kind !== "method")
        return null;
    const parameters = item.parameters ?? [];
    if (!item.signature_complete && !parameters.length && item.returns == null)
        return "Declared signature absent";
    const input = parameters.map(parameter => `${parameter.name}: ${parameter.annotation ?? "absent"}`).join(", ");
    return `(${input}) → ${item.returns ?? "absent"}${item.signature_complete ? "" : " · incomplete"}`;
}
function relationDirection(edge) {
    const directions = {
        call: "calls", source_call: "may call", import: "imports", import_site: "imports",
        requires: "requires", interface: "declares an interface to",
    };
    const source = known.get(edge.source);
    const target = edge.target ? known.get(edge.target) : undefined;
    const from = source?.display_name ?? source?.name ?? edge.source_name ?? edge.source;
    const to = edge.declaration ?? target?.display_name ?? target?.name ?? edge.target_name ?? edge.target ?? "UNKNOWN target";
    const site = edge.kind === "source_call" ? edge.evidence?.find(item => item.role === "call_site") : undefined;
    return from + (site ? ":" + site.line : "") + " " + (directions[edge.kind] ?? "→") + " " + to;
}
function relationLabel(edge) {
    const kinds = {
        requires: "Requires", import: "Import", import_site: "Import · observed, static", interface: "Interface",
        call: "Call", source_call: "Call target", inferred_receiver: "Inferred receiver",
    };
    const kind = kinds[edge.kind] ?? edge.kind;
    if (edge.kind === "call" && edge.resolution !== "resolved")
        return kind + " · UNKNOWN";
    const statuses = { unresolved: " · UNKNOWN", declared: " · Declared", candidate: " · UNKNOWN" };
    return kind + (statuses[edge.resolution] ?? "");
}
export function createEvidenceView({ openInspector, stopStoryPlayback, reopenStory, showStory, backToScope, }) {
    function appendRelation(relation) {
        const text = relationDirection(relation) + " · " + relationLabel(relation);
        const link = button(text, () => showEvidence(relation), "detail-btn");
        details.append(breakPath(link, text));
        const target = relation.target ? known.get(relation.target) : undefined;
        const signature = target && declaredSignature(target);
        if (signature)
            details.append(element("p", signature, "meta"));
        if (relation.evidence_ids?.length)
            details.append(element("p", relation.evidence_ids.join(", "), "meta"));
    }
    async function showAggregates(edges, title) {
        const request = ++state.request;
        openInspector();
        selectionHeading(title, "Relations");
        for (const edge of edges) {
            if (!edge.aggregate_id) {
                appendRelation(edge);
                continue;
            }
            let cursor = "";
            do {
                const result = await fetchAggregate(edge.aggregate_id, 200, cursor);
                if (request !== state.request)
                    return;
                if (!cursor && typeof result.total === "number" && typeof result.count === "number" &&
                    result.total !== result.count) {
                    details.append(element("p", result.total + " relations · " + result.count + (edge.kind === "import" ? " recorded imports" : " recorded sites"), "meta"));
                }
                if (!cursor)
                    for (const origin of result.origin_counts) {
                        const label = [origin.part, origin.source_kind, origin.kind].filter(Boolean).join(" · ");
                        details.append(element("p", label + " · " + origin.total + " relations · " + origin.count + " recorded", "meta"));
                    }
                for (const relation of result.items)
                    appendRelation(relation);
                cursor = result.next_cursor;
            } while (cursor);
        }
        details.focus({ preventScroll: true });
    }
    async function showEvidence(edge) {
        if (edge.aggregate && edge.aggregate_id)
            return showAggregates([edge], relationDirection(edge));
        const request = ++state.request;
        openInspector();
        const result = await fetchEvidence(edge.id, 30);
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
                const link = button(text, () => showSource(item.reference), "detail-btn");
                details.append(breakPath(link, text));
            }
            if (page.next_cursor) {
                const more = button("More source locations", async () => {
                    const next = await fetchEvidence(edge.id, 30, page.next_cursor ?? undefined);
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
    async function showSource(reference, start) {
        const request = ++state.request;
        stopStoryPlayback();
        const result = await fetchSource(reference, 32, start);
        if (request !== state.request)
            return;
        openInspector();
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
            source.append(button("Previous lines", () => showSource(reference, Math.max(1, result.start - 32))));
        }
        if (result.lines.length === 32) {
            source.append(button("Next lines", () => showSource(reference, result.start + 32)));
        }
        cards.replaceChildren(source);
        selectionHeading(result.path, "Source");
        details.append(element("p", "Lines from the indexed source reference."));
        const step = state.hops[state.storyIndex];
        if (step && get("story").getAttribute("aria-pressed") === "true") {
            get("story-controls").hidden = true;
            details.append(button("Back to Story", reopenStory, "detail-btn"));
            get("breadcrumbs").replaceChildren(button("Story", reopenStory), element("span", "/", "muted"), element("strong", "Source"));
        }
        else {
            details.append(button("Back to scope", backToScope, "detail-btn"));
        }
    }
    return { appendRelation, showAggregates, showEvidence, showSource };
}
