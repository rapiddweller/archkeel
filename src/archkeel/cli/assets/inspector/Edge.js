import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { useState } from "react";
import { EvidenceSites } from "./EvidenceSites.js";
import { count, relationKind } from "./view-model.js";
export function Relation({ edge, children }) {
    const [opened, setOpened] = useState(false);
    return _jsxs("details", { className: "inspector-relation", "data-relation-id": edge.id, onToggle: event => { if (event.currentTarget.open)
            setOpened(true); }, children: [_jsxs("summary", { children: [edge.source_name ?? edge.source, _jsx("wbr", {}), " \u2192 ", edge.target_name ?? edge.target ?? "unresolved target", _jsx("wbr", {}), " · ", relationKind(edge.kind)] }), opened && _jsxs(_Fragment, { children: [_jsx(Edge, { edge: edge, open: true }), children] })] });
}
export function Edge({ edge, open = false, origin }) {
    return _jsxs(_Fragment, { children: [_jsxs("details", { open: true, children: [_jsx("summary", { children: "Relation" }), _jsxs("dl", { children: [_jsx("dt", { children: "Kind" }), _jsx("dd", { children: edge.kind }), origin && _jsxs(_Fragment, { children: [_jsx("dt", { children: "Origin" }), _jsx("dd", { children: origin })] }), _jsx("dt", { children: "Resolution" }), _jsx("dd", { children: edge.resolution }), _jsx("dt", { children: "Count" }), _jsx("dd", { children: count(edge.count) }), _jsx("dt", { children: "Provenance" }), _jsx("dd", { children: typeof edge.provenance === "object" ?
                                    `${edge.provenance.document} · ${edge.provenance.declaration_id}` : edge.provenance ?? "not established" })] })] }), _jsx(EvidenceSites, { id: edge.id, open: open })] });
}
