import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { useState } from "react";
import "@xyflow/react/dist/style.css";
import "./whiteboard.css";
import { MapDiagram } from "./MapDiagram.js";
import { RelationLegend } from "./edges.js";
import { relationSummary } from "./relations.js";
import { UmlDiagram } from "./uml.js";
const views = [
    { id: "map", text: "Scope map" },
    { id: "interfaces", text: "UML interfaces" },
    { id: "classes", text: "UML classes" },
];
export function Whiteboard(props) {
    const { response, artifact } = props;
    const [view, setView] = useState("map");
    const { scope_counts: counts, declared_uml: uml } = response;
    const { outside, publisherNotDrawn } = relationSummary(counts);
    const active = uml ? view : "map";
    const format = (count) => count.toLocaleString();
    return _jsxs("section", { className: "ak-wb", "aria-label": "Architecture whiteboard", "data-artifact": artifact, children: [uml && _jsxs("nav", { className: "ak-wb-views", "aria-label": "Declared UML views", children: [views.map(({ id, text }) => _jsx("button", { type: "button", "aria-pressed": active === id, onClick: () => setView(id), children: text }, id)), _jsx("span", { children: "Declared UML \u00B7 whole contract" })] }), active === "map" || !uml ? _jsxs(_Fragment, { children: [_jsxs("header", { className: "ak-wb-summary", children: [artifact === "target" && !uml && _jsx("span", { children: "UML not declared" }), _jsx(RelationLegend, {}), _jsxs("details", { className: "ak-wb-outside", children: [_jsxs("summary", { children: ["Outside scope \u00B7 ", format(outside)] }), _jsxs("dl", { children: [_jsx("dt", { children: "Boundary" }), _jsx("dd", { children: format(counts.boundary.underlying) }), _jsx("dt", { children: "External" }), _jsx("dd", { children: format(counts.external.underlying) }), _jsx("dt", { children: "No linked target" }), _jsx("dd", { children: format(counts.untargeted.underlying) })] })] }), _jsxs("span", { title: "Underlying relations that the publisher does not mark for drawing", children: [format(publisherNotDrawn), " underlying relations not drawn by the publisher"] }), (!response.scope_complete || response.coverage?.complete === false) &&
                                _jsxs("strong", { className: "ak-wb-incomplete", children: ["Incomplete scope", !response.scope_complete && response.next_cursor ? " · more pages" : ""] })] }), _jsx(MapDiagram, { ...props, observed: artifact === "discovery" || response.coverage?.observed_only === true })] }) : _jsx(UmlDiagram, { uml: uml, view: active }, `${response.snapshot}:${active}`)] });
}
