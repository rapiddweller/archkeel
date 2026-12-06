import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { useState } from "react";
import { Edge } from "./Edge.js";
import { PAGE_SIZE, sectionState } from "./view-model.js";
export function Bundle({ bundle, complete }) {
    const [limit, setLimit] = useState(PAGE_SIZE);
    const state = sectionState({ loaded: true, loading: false, failed: false, count: bundle.relations.length,
        hasMore: limit < bundle.relations.length, complete, reason: null });
    return _jsxs(_Fragment, { children: [_jsxs("dl", { className: "inspector-identity", children: [_jsxs("div", { children: [_jsx("dt", { children: "Source" }), _jsx("dd", { children: bundle.source.display_name ?? bundle.source.name })] }), _jsxs("div", { children: [_jsx("dt", { children: "Target" }), _jsx("dd", { children: bundle.target.display_name ?? bundle.target.name })] }), _jsxs("div", { children: [_jsx("dt", { children: "Kind" }), _jsx("dd", { children: bundle.kind })] }), _jsxs("div", { children: [_jsx("dt", { children: "Origin" }), _jsx("dd", { children: bundle.origin })] }), _jsxs("div", { children: [_jsx("dt", { children: "Relations loaded" }), _jsx("dd", { children: bundle.relations.length })] })] }), _jsx("h3", { children: "Published relations" }), _jsxs("p", { className: "inspector-muted", children: [state.label, state.reason && `: ${state.reason}`] }), bundle.relations.slice(0, limit).map(edge => _jsxs("details", { children: [_jsxs("summary", { children: [edge.source_name ?? edge.source, " \u2192 ", edge.target_name ?? edge.target ?? "unresolved target", " \u00B7 ", edge.kind, " \u00B7 ", edge.resolution] }), _jsx(Edge, { edge: edge })] }, edge.id)), limit < bundle.relations.length && _jsx("button", { onClick: () => setLimit(limit + PAGE_SIZE), children: "Show more" })] });
}
