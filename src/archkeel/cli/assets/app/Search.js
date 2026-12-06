import { jsx as _jsx, jsxs as _jsxs } from "react/jsx-runtime";
import { useEffect, useState } from "react";
import { fetchSearch } from "../studio-api.js";
import { canOpenScope } from "./workspace-state.js";
export function Search({ parent, onOpen, onSelect }) {
    const [request, setRequest] = useState(null);
    const [page, setPage] = useState(null);
    const [error, setError] = useState(null);
    useEffect(() => {
        if (!request)
            return;
        let active = true;
        void fetchSearch({ text: request.text, cursor: request.cursor, parent, limit: 12 }).then(page => { if (active)
            setPage(page); }, (error) => {
            if (active)
                setError(error instanceof Error ? error.message : "The search failed.");
        });
        return () => { active = false; };
    }, [request, parent]);
    function search(next) {
        setError(null);
        setPage(null);
        setRequest(next);
    }
    function submit(event) {
        event.preventDefault();
        const input = new FormData(event.currentTarget).get("search");
        if (typeof input === "string" && input.trim())
            search({ text: input.trim(), previous: [] });
    }
    return _jsxs("section", { className: "studio-search", "aria-label": "Search", children: [_jsxs("form", { id: "search-form", onSubmit: submit, children: [_jsx("input", { id: "search", name: "search", "aria-label": "Search structure", placeholder: "Search structure", type: "search", required: true, maxLength: 180, onChange: event => {
                            if (!event.currentTarget.value)
                                search(null);
                        } }), _jsx("button", { children: "Search" })] }), request ? _jsxs("section", { className: "studio-search-results", "aria-label": "Search results", children: [_jsx("button", { type: "button", onClick: () => search(null), children: "Close search results" }), error ? _jsxs("p", { role: "alert", children: [error, " ", _jsx("button", { type: "button", onClick: () => search({ ...request }), children: "Retry" })] })
                        : page === null ? _jsx("p", { role: "status", children: "Searching\u2026" })
                            : page.items.length === 0 ? _jsx("p", { role: "status", children: "No results." })
                                : _jsx("ul", { children: page.items.map(item => {
                                        const name = item.display_name ?? item.name;
                                        return _jsxs("li", { "data-result-id": item.id, children: [_jsx("button", { type: "button", onClick: () => { search(null); onSelect(item); }, children: name }), item.path ? _jsx("small", { children: item.path }) : null, canOpenScope(item) ? _jsx("button", { type: "button", "aria-label": `Open ${name}`, onClick: () => { search(null); onOpen(item); }, children: "Open" }) : null] }, item.id);
                                    }) }), request.previous.length ? _jsx("button", { type: "button", onClick: () => search({
                            text: request.text, cursor: request.previous.at(-1), previous: request.previous.slice(0, -1),
                        }), children: "Previous results" }) : null, page?.next_cursor ? _jsx("button", { type: "button", onClick: () => {
                            if (page.next_cursor)
                                search({
                                    text: request.text, cursor: page.next_cursor, previous: [...request.previous, request.cursor],
                                });
                        }, children: "More results" }) : null] }) : null] });
}
