import { jsx as _jsx, jsxs as _jsxs } from "react/jsx-runtime";
import { BaseEdge, MarkerType, getSmoothStepPath } from "@xyflow/react";
import { itemName } from "./card-details.js";
import { bundleId } from "./relations.js";
const appearance = {
    permission: { color: "#a088d3", dash: "7 5", marker: MarkerType.Arrow, label: "Permitted dependency" },
    interface: { color: "#40bca5", dash: "10 3 2 3", marker: MarkerType.ArrowClosed, label: "Declared interface" },
    observed: { color: "#6d9fcf", dash: undefined, marker: MarkerType.ArrowClosed, label: "Observed relation" },
};
export function relationStyle(relation) {
    if (relation.kind === "requires")
        return appearance.permission;
    if (relation.kind === "interface")
        return appearance.interface;
    return appearance.observed;
}
export function mapEdge(bundle, route, focused, muted, activate) {
    const { color, dash, marker, label } = relationStyle(bundle);
    const [relation] = bundle.relations;
    const projected = relation.source !== bundle.source.id || relation.target !== bundle.target.id;
    const count = bundle.relations.length > 1 || projected ? bundle.relations.length
        : relation.aggregate ? relation.count : undefined;
    const text = count === undefined ? undefined : `×${count.toLocaleString()}`;
    const title = bundle.relations.length === 1 ? relation.title ?? label : label;
    return {
        id: bundleId(bundle), source: bundle.source.id, target: bundle.target.id, type: "published",
        label: text ?? (bundle.kind === "interface" ? title : undefined),
        ariaLabel: [title, itemName(bundle.source), itemName(bundle.target), text].filter(Boolean).join(" · "),
        ariaRole: "button",
        domAttributes: { onKeyDown: event => {
                if (event.key !== "Enter" && event.key !== " ")
                    return;
                event.preventDefault();
                event.stopPropagation();
                activate(bundle);
            } },
        markerEnd: { type: marker, color, width: 14, height: 14 },
        style: { stroke: color, strokeDasharray: dash },
        className: muted ? "ak-wb-edge-muted" : focused ? "ak-wb-edge-focused" : undefined,
        data: { bundle, route },
        zIndex: focused ? 4 : 1,
    };
}
function RoutedEdge(props) {
    const { id, data, markerEnd, label, style } = props;
    const route = data?.route;
    let [path, labelX, labelY] = route ? ["", 0, 0] : getSmoothStepPath({
        sourceX: props.sourceX, sourceY: props.sourceY, sourcePosition: props.sourcePosition,
        targetX: props.targetX, targetY: props.targetY, targetPosition: props.targetPosition, borderRadius: 0,
    });
    let longest = 0;
    for (const section of route ?? []) {
        for (const [index, point] of section.entries()) {
            const previous = section[index - 1];
            path += ` ${previous ? "L" : "M"}${point.x},${point.y}`;
            if (!previous)
                continue;
            const length = Math.abs(point.x - previous.x) + Math.abs(point.y - previous.y);
            if (length > longest) {
                longest = length;
                labelX = (point.x + previous.x) / 2;
                labelY = (point.y + previous.y) / 2;
            }
        }
    }
    return _jsx(BaseEdge, { id: id, path: path, markerEnd: markerEnd, style: style, label: label, labelX: labelX, labelY: labelY - 9, labelShowBg: true, labelBgPadding: [4, 3] });
}
export const mapEdgeTypes = { published: RoutedEdge };
export function RelationLegend() {
    return _jsx("ul", { className: "ak-wb-legend", "aria-label": "Relation legend", children: Object.values(appearance).map(({ color, dash, marker, label }) => _jsxs("li", { children: [_jsxs("svg", { width: "26", height: "12", viewBox: "0 0 26 12", "aria-hidden": "true", children: [_jsx("path", { d: "M1 6H24", stroke: color, strokeDasharray: dash }), _jsx("path", { d: "M19 2L25 6L19 10", stroke: color, fill: marker === MarkerType.Arrow ? "none" : color })] }), label] }, label)) });
}
