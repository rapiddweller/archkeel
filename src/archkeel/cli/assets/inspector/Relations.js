import { jsxs as _jsxs, jsx as _jsx, Fragment as _Fragment } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { fetchAggregate, fetchRelations, fetchSearch } from "../studio-api.js";
import { Relation } from "./Edge.js";
import { currentReply, groupConnections, PAGE_SIZE, sectionState } from "./view-model.js";
export function Relations({ item, kind, direction, title, known, onSelect, coverage, artifact, projected }) {
    const [edges, setEdges] = useState([]);
    const [cursor, setCursor] = useState(null);
    const [loaded, setLoaded] = useState(false);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState(null);
    const token = useRef(0);
    const declared = kind === "requires" || kind === "interface";
    const matches = (edge) => (edge.kind === kind || (kind === "import" && edge.kind === "import_site")) &&
        (declared ? edge.resolution === "declared" : edge.resolution !== "declared");
    const mapEdges = projected?.filter(matches);
    const onMap = Boolean(mapEdges?.length);
    const observed = artifact !== "target" && !declared;
    const initiallyOpen = onMap || (item.kind === "module" && observed && kind === "import" && direction === "out");
    const load = (next) => {
        const request = ++token.current;
        setLoading(true);
        setError(null);
        fetchRelations({ element: item.id, kind: kind === "import" ? undefined : kind, direction, limit: PAGE_SIZE, cursor: next }).then(page => {
            if (!currentReply(request, token.current))
                return;
            const selected = page.items.filter(matches);
            setEdges(previous => next ? [...previous, ...selected] : selected);
            setCursor(page.next_cursor);
            setLoaded(true);
            setLoading(false);
        }).catch(() => {
            if (currentReply(request, token.current)) {
                setError("Could not load relations.");
                setLoading(false);
            }
        });
    };
    useEffect(() => () => { token.current++; }, [item.id, kind, direction]);
    const open = async (id, name) => {
        const request = token.current;
        try {
            const found = known.find(entry => entry.id === id) ??
                (await fetchSearch({ text: name, limit: PAGE_SIZE })).items.find(entry => entry.id === id);
            if (!currentReply(request, token.current))
                return;
            if (found)
                onSelect(found);
            else
                setError("The related item is not in the search results.");
        }
        catch {
            if (currentReply(request, token.current))
                setError("Could not load the related item.");
        }
    };
    const listed = mapEdges?.length ? mapEdges : edges;
    const state = sectionState({ loaded: onMap || loaded, loading, failed: error !== null, count: listed.length,
        hasMore: cursor !== null, complete: coverage?.complete === true && coverage.truncated !== true,
        reason: artifact === "target" && kind !== "requires" && kind !== "interface" ? "Target has no source verification." :
            kind === "call" && item.language === "rust" ? "Rust call resolution covers direct calls to local functions only." :
                kind === "call" && (!item.language || !coverage?.parts?.some(part => part.language === item.language && part.facts?.calls != null)) ?
                    "Call coverage is not published." : null });
    function relatedItem(edge) {
        const id = direction === "in" ? edge.source : edge.target;
        const name = (direction === "in" ? edge.source_name : edge.target_name) ?? id;
        return _jsxs(_Fragment, { children: [id && name && _jsxs("button", { onClick: () => void open(id, name), children: ["Select ", name] }), kind === "call" && direction === "in" && _jsxs(_Fragment, { children: [edge.evidence?.length ? _jsx("div", { children: edge.evidence.filter((site, index, sites) => sites.findIndex(other => other.path === site.path && other.line === site.line) === index)
                                .map(site => _jsxs("div", { children: [site.path, ":", site.line] }, `${site.path}:${site.line}`)) }) :
                            _jsx("div", { className: "inspector-muted", children: "Caller location is not published." }), _jsx("div", { className: "inspector-muted", children: "Caller component is not published." })] }), kind === "interface" && _jsxs("div", { children: [edge.title ?? "Untitled interface", edge.schema && _jsxs(_Fragment, { children: [" \u00B7 ", edge.schema] })] })] });
    }
    return _jsxs("details", { open: initiallyOpen, onToggle: event => {
            if (event.currentTarget.open && !onMap && (declared || observed) && !loaded && !loading && !error)
                load();
        }, children: [_jsxs("summary", { children: [title, listed.length > 0 && ` (${listed.length.toLocaleString()} ${onMap ? "on this map" : "loaded"})`] }), _jsxs("p", { className: "inspector-muted", children: [state.label, state.reason && `: ${state.reason}`] }), loading && _jsx("p", { children: "Loading\u2026" }), groupConnections(listed).map(group => _jsx(ConnectionGroup, { title: `${direction === "in" ? "Incoming" : "Outgoing"} ${group.label} × ${group.count.toLocaleString()} · ${group.resolution}`, origin: group.origin, partial: cursor !== null, edges: group.relations, relatedItem: relatedItem }, group.id)), error && _jsxs("p", { role: "alert", children: [error, " ", _jsx("button", { onClick: () => load(cursor ?? undefined), children: "Retry" })] }), cursor && !loading && !error && _jsx("button", { onClick: () => load(cursor), children: "Show more" })] });
}
function ConnectionGroup({ title, origin, partial, edges, relatedItem }) {
    const [opened, setOpened] = useState(false);
    return _jsxs("details", { className: "inspector-connections", onToggle: event => { if (event.currentTarget.open)
            setOpened(true); }, children: [_jsxs("summary", { children: [title, origin && _jsxs("span", { className: "inspector-muted", children: [" \u00B7 ", origin] }), partial && " · loaded"] }), opened && edges.map(edge => edge.aggregate_id
                ? _jsx(Aggregate, { id: edge.aggregate_id, relatedItem: relatedItem }, edge.id)
                : _jsx(Relation, { edge: edge, children: relatedItem(edge) }, edge.id))] });
}
function Aggregate({ id, relatedItem }) {
    const [edges, setEdges] = useState([]);
    const [cursor, setCursor] = useState();
    const [error, setError] = useState(false);
    const [request, setRequest] = useState({});
    const [pending, setPending] = useState(true);
    useEffect(() => {
        let active = true;
        void fetchAggregate(id, PAGE_SIZE, request.cursor).then(page => {
            if (!active)
                return;
            setEdges(previous => request.cursor ? [...previous, ...page.items] : page.items);
            setCursor(page.next_cursor);
            setPending(false);
        }, () => {
            if (!active)
                return;
            setError(true);
            setPending(false);
        });
        return () => { active = false; };
    }, [id, request]);
    function load(next) {
        setError(false);
        setPending(true);
        setRequest({ cursor: next });
    }
    return _jsxs(_Fragment, { children: [edges.map(edge => _jsx(Relation, { edge: edge, children: relatedItem(edge) }, edge.id)), pending && _jsx("p", { role: "status", children: "Loading relations\u2026" }), error && _jsxs("p", { role: "alert", children: ["Could not load relations. ", _jsx("button", { onClick: () => load(request.cursor), children: "Retry" })] }), cursor && !pending && !error && _jsx("button", { onClick: () => load(cursor), children: "Show more relations" })] });
}
