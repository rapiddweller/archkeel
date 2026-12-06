import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { createContext, useContext, useEffect, useId, useMemo, useState } from "react";
import { Background, Controls, ReactFlow, useEdgesState, useNodesState, } from "@xyflow/react";
import { declaredLayout, readLayout } from "./layout.js";
import { CardHandles } from "./nodes.js";
const Metadata = createContext(null);
function signature(member) {
    if (member.signature === null)
        return " · signature: null";
    if (member.signature === undefined)
        return " · signature not declared";
    const parameters = member.signature.parameters?.map((parameter) => `${parameter.name}: ${parameter.annotation === null ? "null" : parameter.annotation ?? "type not declared"}`).join(", ") ?? "parameters not declared";
    const returns = member.signature.returns === null ? "null" : member.signature.returns ?? "return not declared";
    return `(${parameters}): ${returns}`;
}
const visibility = new Map([
    ["public", "+ "], ["private", "- "], ["protected", "# "], ["package", "~ "],
]);
function memberVisibility(member) {
    if (member.visibility === null)
        return "visibility: null ";
    const kind = member.visibility?.kind;
    if (kind === undefined)
        return "visibility not declared ";
    if (kind === null)
        return "visibility kind: null ";
    return visibility.get(kind) ?? `visibility: ${kind} `;
}
function annotation(member) {
    return member.annotation === null ? "null" : member.annotation ?? "type not declared";
}
function UmlCard({ data }) {
    const { entity, members } = data;
    const select = useContext(Metadata);
    const sections = [
        { title: "Attributes", entries: members.filter((member) => member.kind === "attribute") },
        { title: "Operations", entries: members.filter((member) => member.kind === "method") },
        { title: "Literals", entries: members.filter((member) => member.kind === "enum_literal") },
    ];
    return _jsxs("div", { className: "ak-wb-uml-card", "data-uml-kind": entity.kind, children: [_jsx(CardHandles, {}), _jsxs("button", { className: "ak-wb-uml-head nodrag", type: "button", onClick: () => select?.(entity), children: [_jsxs("span", { className: "ak-wb-stereotype", children: ["\u00AB", entity.kind, "\u00BB"] }), _jsx("strong", { children: entity.qualified_name.split(".").at(-1) })] }), entity.kind === "type_alias" && _jsxs("div", { className: "ak-wb-uml-compartment", children: ["Type: ", annotation(entity)] }), sections.filter(({ entries }) => entries.length > 0).map(({ title, entries }) => _jsxs("section", { className: "ak-wb-uml-compartment", children: [_jsx("h3", { children: title }), entries.map((member) => _jsxs("button", { className: "ak-wb-uml-member nodrag", type: "button", onClick: () => select?.(member), children: [memberVisibility(member), member.qualified_name.split(".").at(-1), member.kind === "attribute" && `: ${annotation(member)}`, member.kind === "method" && signature(member)] }, member.id))] }, title))] });
}
function selectUml(uml, view) {
    const declaredEntities = uml.entities ?? [];
    const declaredRelations = uml.relationships ?? [];
    const kinds = view === "interfaces" ? ["interface"] : ["class", "enum", "type_alias"];
    const selected = new Set(declaredEntities.filter((item) => kinds.includes(item.kind)).map((item) => item.id));
    const implementers = new Set(view === "interfaces" ? declaredRelations.flatMap((item) => item.kind === "realizes" && item.target_id && selected.has(item.target_id) ? [item.source_id] : []) : []);
    const entities = declaredEntities.filter((item) => selected.has(item.id) ||
        (implementers.has(item.id) && (item.kind === "class" || item.kind === "enum")));
    const byId = new Map(entities.map((entity) => [entity.id, entity]));
    const relations = declaredRelations.filter((item) => {
        if (item.target_id == null)
            return false;
        const source = byId.get(item.source_id);
        const target = byId.get(item.target_id);
        if (!source || !target)
            return false;
        if (item.kind === "realizes")
            return (source.kind === "class" || source.kind === "enum") && target.kind === "interface";
        return ["imports", "calls", "references", "creates", "requires"].includes(item.kind);
    });
    const drawn = new Set(relations);
    const members = new Map();
    for (const entity of declaredEntities) {
        if (!entity.parent_id)
            continue;
        const siblings = members.get(entity.parent_id) ?? [];
        siblings.push(entity);
        members.set(entity.parent_id, siblings);
    }
    return {
        entities, relations, members,
        omitted: declaredRelations.filter((item) => !drawn.has(item)),
        omittedEntities: declaredEntities.filter((item) => !byId.has(item.id) && !(item.parent_id && byId.has(item.parent_id))),
    };
}
const nodeTypes = { uml: UmlCard };
export function UmlDiagram({ uml, view }) {
    const [nodes, setNodes, onNodesChange] = useNodesState([]);
    const [edges, setEdges, onEdgesChange] = useEdgesState([]);
    const [selection, select] = useState(null);
    const [ready, setReady] = useState();
    const [error, setError] = useState();
    const marker = useId();
    const realization = `${marker}-realization`;
    const dependency = `${marker}-dependency`;
    const { entities, relations, members, omitted, omittedEntities } = useMemo(() => selectUml(uml, view), [uml, view]);
    useEffect(() => {
        if (!entities.length)
            return;
        let active = true;
        const graph = declaredLayout(entities.map((item) => ({
            id: item.id, width: 300, height: 190 + 38 * (members.get(item.id)?.length ?? 0),
        })), relations.map((item) => ({ id: item.id, sources: [item.source_id], targets: [item.target_id] })));
        async function place() {
            try {
                const output = await window.ArchkeelReportPlacement.layout(graph);
                if (!active)
                    return;
                const { nodes: placed } = readLayout(output);
                const byId = new Map(placed.map((node) => [node.id, node]));
                setNodes(entities.map((entity) => ({
                    id: entity.id, type: "uml", position: byId.get(entity.id)?.position ?? { x: 0, y: 0 },
                    ariaLabel: `${entity.qualified_name}, declared ${entity.kind}`,
                    data: { entity, members: members.get(entity.id) ?? [] },
                })));
                setEdges(relations.map((item) => ({
                    id: item.id, source: item.source_id, target: item.target_id, label: item.kind, type: "step",
                    markerEnd: item.kind === "realizes" ? realization : dependency,
                    style: { stroke: "#a088d3", strokeDasharray: "6 4" },
                })));
                setReady(uml);
            }
            catch {
                if (active)
                    setError(uml);
            }
        }
        void place();
        return () => { active = false; };
    }, [uml, entities, relations, members, realization, dependency, setNodes, setEdges]);
    const failed = error === uml;
    const undrawnEntities = failed ? uml.entities ?? [] : omittedEntities;
    const undrawnRelations = failed ? uml.relationships ?? [] : omitted;
    return _jsxs(_Fragment, { children: [_jsxs("details", { className: "ak-wb-uml-omitted", children: [_jsxs("summary", { children: [uml.relationships ? `${undrawnRelations.length} declared relationships not drawn` : "UML relationships not declared", " · ", uml.entities ? `${undrawnEntities.length} declared entities not drawn` : "UML entities not declared"] }), _jsx("ul", { children: undrawnEntities.map((item) => _jsxs("li", { children: [item.qualified_name, " \u00B7 ", item.kind, " ", _jsx("pre", { children: JSON.stringify(item, null, 2) })] }, item.id)) }), _jsx("ul", { children: undrawnRelations.map((item) => _jsxs("li", { children: [item.source_id, " \u2192 ", item.target_id ?? "not declared", " \u00B7 ", item.kind, _jsx("pre", { children: JSON.stringify(item, null, 2) })] }, item.id)) })] }), _jsxs("div", { className: "ak-wb-stage", children: [_jsx("svg", { className: "ak-wb-definitions", width: "0", height: "0", "aria-hidden": "true", children: _jsxs("defs", { children: [_jsx("marker", { id: realization, viewBox: "0 0 12 12", refX: "12", refY: "6", markerWidth: "12", markerHeight: "12", orient: "auto", markerUnits: "strokeWidth", children: _jsx("path", { d: "M0 0L12 6L0 12Z", fill: "#192735", stroke: "#a088d3" }) }), _jsx("marker", { id: dependency, viewBox: "0 0 12 12", refX: "11", refY: "6", markerWidth: "12", markerHeight: "12", orient: "auto", markerUnits: "strokeWidth", children: _jsx("path", { d: "M1 1L11 6L1 11", fill: "none", stroke: "#a088d3" }) })] }) }), !uml.entities ? _jsx("p", { className: "ak-wb-state", children: "UML entities not declared." })
                        : !entities.length ? _jsxs("p", { className: "ak-wb-state", children: ["No declared ", view, " available."] })
                            : failed ? _jsx("p", { className: "ak-wb-state", role: "alert", children: "The declared UML layout failed." })
                                : ready !== uml ? _jsx("p", { className: "ak-wb-state", role: "status", children: "Arranging the diagram\u2026" })
                                    : _jsx(Metadata.Provider, { value: select, children: _jsxs(ReactFlow, { nodes: nodes, edges: edges, onNodesChange: onNodesChange, onEdgesChange: onEdgesChange, nodeTypes: nodeTypes, nodesConnectable: false, nodesFocusable: false, deleteKeyCode: null, fitView: true, fitViewOptions: { maxZoom: 1.15 }, minZoom: 0.06, children: [_jsx(Background, { gap: 20, color: "#344557" }), _jsx(Controls, { showInteractive: false })] }) }), selection && _jsxs("aside", { className: "ak-wb-uml-selection", "aria-label": "Declared UML selection", children: [_jsx("button", { type: "button", onClick: () => select(null), children: "Close" }), _jsx("strong", { children: selection.qualified_name }), _jsx("pre", { children: JSON.stringify(selection, null, 2) })] })] })] });
}
