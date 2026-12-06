import { jsx as _jsx, Fragment as _Fragment, jsxs as _jsxs } from "react/jsx-runtime";
import { createContext, useContext } from "react";
import { Handle, Position } from "@xyflow/react";
import { cardDetails, cardKind, isOperation, itemName } from "./card-details.js";
import { relationStyle } from "./edges.js";
import { bundleId } from "./relations.js";
export const NodeActions = createContext(null);
function useItemKeys(item) {
    const actions = useContext(NodeActions);
    return (event) => {
        if (event.key !== "Enter" && event.key !== " ")
            return;
        event.preventDefault();
        event.stopPropagation();
        if (event.key === "Enter")
            actions?.onOpen(item);
        else
            actions?.onSelect(item);
    };
}
export function CardHandles({ vertical = false }) {
    return _jsxs(_Fragment, { children: [_jsx(Handle, { type: "target", position: vertical ? Position.Top : Position.Left, isConnectable: false }), _jsx(Handle, { type: "source", position: vertical ? Position.Bottom : Position.Right, isConnectable: false })] });
}
function InternalRelations({ bundles }) {
    const actions = useContext(NodeActions);
    return _jsx("div", { className: "ak-wb-internal", children: bundles.map(bundle => {
            const { color, label } = relationStyle(bundle);
            const count = bundle.relations.length;
            return _jsxs("button", { type: "button", className: "nodrag nopan", title: `${label} · ${bundle.kind} · ${bundle.origin}`, style: { color }, onClick: event => {
                    event.stopPropagation();
                    actions?.onSelectBundle(bundle);
                }, onDoubleClick: event => event.stopPropagation(), children: [count.toLocaleString(), " internal ", count === 1 ? "relation" : "relations"] }, bundleId(bundle));
        }) });
}
function MapCard({ data: { item, observed, vertical, outside, internal, label }, selected }) {
    const onKeyDown = useItemKeys(item);
    const details = cardDetails(item);
    const name = itemName(item);
    return _jsxs("div", { className: `ak-wb-card${item.is_planned ? " ak-wb-planned" : ""}${outside ? " ak-wb-stub" : ""}`, children: [_jsx(CardHandles, { vertical: vertical }), _jsxs("button", { className: "ak-wb-card-button", type: "button", "aria-label": `${name}, ${item.kind}`, "aria-pressed": selected, title: item.name, onKeyDown: onKeyDown, children: [_jsxs("span", { className: "ak-wb-stereotype", children: [cardKind(item, observed), item.is_planned ? " · planned" : "", outside ? " · outside" : ""] }), _jsx("strong", { className: "ak-wb-name", children: label ?? name }), details.length > 0 && _jsx("span", { className: `ak-wb-compartment${isOperation(item) || item.annotation !== undefined ? " ak-wb-signature" : ""}`, children: details.join(" · ") })] }), internal && _jsx(InternalRelations, { bundles: internal })] });
}
function GroupCard({ data: { item, observed, vertical, count, countLabel, layer, internal }, selected }) {
    const actions = useContext(NodeActions);
    const onKeyDown = useItemKeys(item);
    const name = itemName(item);
    return _jsxs("div", { className: `ak-wb-group${layer ? " ak-wb-layer" : ""}`, children: [_jsx(CardHandles, { vertical: vertical }), _jsxs("div", { className: "ak-wb-group-head", children: [_jsxs("button", { className: "ak-wb-group-name", type: "button", "aria-label": `${name}, ${item.kind}`, "aria-pressed": selected, title: item.name, onKeyDown: onKeyDown, children: [_jsx("span", { className: "ak-wb-stereotype", children: cardKind(item, observed) }), _jsx("strong", { className: "ak-wb-name", children: name })] }), _jsxs("div", { className: "ak-wb-group-tools", children: [_jsxs("span", { children: [countLabel, " \u203A ", count.toLocaleString()] }), layer && _jsxs("span", { children: [layer.publicCount.toLocaleString(), " public in total"] }), _jsx("button", { type: "button", className: "nodrag nopan", "aria-label": `Open ${name}`, onClick: (event) => {
                                    event.stopPropagation();
                                    actions?.onOpen(item);
                                }, onDoubleClick: (event) => event.stopPropagation(), children: "Open" })] })] }), internal && _jsx(InternalRelations, { bundles: internal })] });
}
export const mapNodeTypes = { card: MapCard, scopeGroup: GroupCard };
