import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { Fragment, useRef, useState } from "react";
import { fetchChildren } from "../studio-api.js";
import { classifierLabel, enumMembers, moduleState, publishedDefinition, signatureParts, surfaceRows, visibilityLabel, } from "./ObservedSurfaceModel.js";
import { PAGE_SIZE, surfaceCount } from "./view-model.js";
const notLoaded = { status: "notLoaded" };
const typeNote = "Types are written text; no published link to their definitions.";
export function ObservedSurface(props) {
    const { item } = props;
    if (item.kind !== "component" && item.kind !== "module")
        return null;
    return _jsx(SurfaceSection, { ...props }, `${props.response.snapshot}:${item.id}`);
}
function SurfaceSection({ item, known, artifact, response, onSelect }) {
    const [results, setResults] = useState(new Map());
    const [query, setQuery] = useState("");
    const [includePackage, setIncludePackage] = useState(false);
    const [page, setPage] = useState(0);
    const pending = useRef(new Set());
    const component = item.kind === "component";
    const selected = results.get(item.id) ?? notLoaded;
    const modules = component
        ? selected.status === "loaded" ? selected.page.items.filter(child => child.kind === "module") : []
        : [item];
    const loaded = modules.flatMap(module => {
        const result = results.get(module.id);
        return result?.status === "loaded" ? [result.page] : [];
    });
    const definitions = loaded.flatMap(reply => reply.items);
    const byId = new Map(known.map(definition => [definition.id, definition]));
    for (const definition of definitions)
        byId.set(definition.id, definition);
    const matching = surfaceRows(definitions, query, includePackage, page);
    const groups = matching.groups.map(group => ({
        ...group, rows: group.items.map(definition => ({ definition, parts: signatureParts(definition) })),
    }));
    const unlinked = groups.some(group => group.rows.some(({ parts }) => parts.some(part => part.kind === "type" && !publishedDefinition(part, byId))));
    const designed = response.edges.some(edge => edge.kind === "interface" && edge.resolution === "declared" &&
        (edge.source === item.id || edge.target === item.id));
    async function load(id) {
        if (pending.current.has(id))
            return;
        pending.current.add(id);
        function save(result) {
            setResults(previous => new Map(previous).set(id, result));
        }
        save({ status: "loading" });
        try {
            const reply = await fetchChildren(id, PAGE_SIZE);
            if (reply.items.some(item => item.parent !== id))
                throw new Error("The reply contains a different parent.");
            save({ status: "loaded", page: reply });
        }
        catch {
            save({ status: "failed" });
        }
        finally {
            pending.current.delete(id);
        }
    }
    return _jsxs("section", { "aria-label": "Observed public surface", children: [_jsx("h3", { children: "Observed public surface" }), _jsxs("p", { className: "inspector-muted", children: ["Observed: read from source. Written visibility or naming convention.", " ", "Declared: stated by the contract as public names.", designed ? " Designed: explicit interface." : null] }), artifact === "target" ? _jsx("p", { children: "Unknown: Target has no source verification." }) : _jsxs(_Fragment, { children: [selected.status === "notLoaded" ? _jsxs("p", { children: ["Not loaded. ", _jsx("button", { type: "button", onClick: () => void load(item.id), children: "Load surface" })] }) : null, !component || selected.status === "loading" || selected.status === "failed" ?
                        _jsx(PageStatus, { result: selected, onRetry: () => void load(item.id) }) : null, component && selected.status === "loaded" && modules.length === 0 ?
                        _jsx("p", { children: "Unknown: No modules are published for this component." }) : null, component && selected.status === "loaded" && selected.page.next_cursor ?
                        _jsx("p", { children: "Unknown: More modules are available." }) : null, modules.length > 0 && component && results.size === 1 ?
                        _jsx("p", { children: "Not loaded. Expand a module to load its definitions." }) : null, loaded.length > 0 ? _jsxs(_Fragment, { children: [_jsxs("label", { children: ["Search observed definitions ", _jsx("input", { type: "search", value: query, onChange: event => {
                                            setQuery(event.currentTarget.value);
                                            setPage(0);
                                        } })] }), _jsx("div", { children: _jsxs("label", { children: [_jsx("input", { type: "checkbox", checked: includePackage, onChange: event => {
                                                setIncludePackage(event.currentTarget.checked);
                                                setPage(0);
                                            } }), " Include package visibility"] }) }), _jsxs("p", { role: "status", children: [surfaceCount(matching.matches, matching.loaded), " loaded"] }), unlinked ? _jsx("p", { className: "inspector-muted", children: typeNote }) : null, matching.matches === 0 ? _jsx("p", { children: "No matches in the loaded rows." }) : null, groups.map(group => _jsxs("section", { children: [_jsxs("h4", { style: { marginBlock: 0 }, children: [group.label, " (", group.total, ")"] }), _jsx("ul", { style: { marginBlock: "4px 12px", paddingInlineStart: 16 }, children: group.rows.map(({ definition, parts }) => _jsx(DefinitionRow, { item: definition, parts: parts, known: byId, onSelect: onSelect }, definition.id)) })] }, group.label)), page > 0 ? _jsx("button", { type: "button", onClick: () => setPage(page - 1), children: "Previous rows" }) : null, (page + 1) * PAGE_SIZE < matching.matches ?
                                _jsx("button", { type: "button", onClick: () => setPage(page + 1), children: "More rows" }) : null] }) : null, component && modules.length > 0 ? _jsxs("details", { open: true, children: [_jsx("summary", { children: "Modules" }), modules.map(module => {
                                const result = results.get(module.id) ?? notLoaded;
                                const state = moduleState(result);
                                return _jsxs("details", { onToggle: event => {
                                        if (event.currentTarget.open && result.status === "notLoaded")
                                            void load(module.id);
                                    }, children: [_jsxs("summary", { children: [module.display_name ?? module.name, " \u00B7 ", state.label] }), _jsx(PageStatus, { result: result, onRetry: () => void load(module.id) })] }, module.id);
                            })] }) : null] })] });
}
function PageStatus({ result, onRetry }) {
    if (result.status === "notLoaded")
        return null;
    const state = moduleState(result);
    return _jsxs("p", { className: "inspector-muted", role: "status", children: [state.label, state.reason ? `: ${state.reason}` : "", result.status === "loaded" && result.page.next_cursor === null ? " Last page loaded." : null, result.status === "failed" ? _jsxs(_Fragment, { children: [" ", _jsx("button", { type: "button", onClick: onRetry, children: "Retry" })] }) : null] });
}
function DefinitionRow({ item, parts, known, onSelect }) {
    const members = enumMembers(item);
    return _jsxs("li", { children: [_jsxs("code", { children: [_jsx("button", { type: "button", style: { minHeight: 24, padding: "2px 6px" }, onClick: () => onSelect(item), children: item.display_name ?? item.name }), _jsx(SignatureParts, { parts: parts, known: known, onSelect: onSelect })] }), _jsxs("div", { className: "inspector-muted", children: [classifierLabel(item), " \u00B7 ", visibilityLabel(item.visibility_detail), item.signature_complete === false ? " · signature incomplete" : null] }), item.declaration_evidence?.map(site => _jsxs("div", { className: "inspector-muted", children: [site.path, ":", site.line] }, site.evidence_id)), members.length ? _jsxs("div", { children: ["Variants: ", _jsx("code", { children: members.join(", ") })] }) : null] });
}
function SignatureParts({ parts, known, onSelect }) {
    return parts.map((part, index) => {
        const target = publishedDefinition(part, known);
        return _jsx(Fragment, { children: target
                ? _jsx("a", { href: "#selection-details", onClick: event => {
                        event.preventDefault();
                        onSelect(target);
                    }, children: part.text })
                : part.text }, index);
    });
}
