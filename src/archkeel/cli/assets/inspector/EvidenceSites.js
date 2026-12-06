import { jsx as _jsx, jsxs as _jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { fetchEvidence } from "../studio-api.js";
import { Source } from "./Source.js";
import { currentReply, PAGE_SIZE, sectionState } from "./view-model.js";
export function EvidenceSites({ id, open = false }) {
    const [sites, setSites] = useState([]);
    const [cursor, setCursor] = useState(null);
    const [loaded, setLoaded] = useState(false);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState(false);
    const [truncated, setTruncated] = useState(false);
    const token = useRef(0);
    const load = (next) => {
        const request = ++token.current;
        setError(false);
        setLoading(true);
        fetchEvidence(id, PAGE_SIZE, next).then(page => {
            if (!currentReply(request, token.current))
                return;
            setSites(previous => next ? [...previous, ...page.items] : page.items);
            setTruncated(page.evidence_truncated);
            setCursor(page.next_cursor);
            setLoaded(true);
            setLoading(false);
        }).catch(() => { if (currentReply(request, token.current)) {
            setError(true);
            setLoading(false);
        } });
    };
    useEffect(() => () => { token.current++; }, [id]);
    const state = sectionState({ loaded, loading, failed: error, count: sites.length,
        hasMore: cursor !== null, complete: false, reason: "Evidence completeness is not established." });
    return _jsxs("details", { open: open, onToggle: event => { if (event.currentTarget.open && !loaded && !loading && !error)
            load(); }, children: [_jsx("summary", { children: "Evidence sites" }), loaded && _jsx("h4", { children: "Dependency evidence" }), _jsxs("p", { className: "inspector-muted", children: [state.label, state.reason && `: ${state.reason}`] }), loading && _jsx("p", { children: "Loading\u2026" }), truncated && _jsx("p", { children: "Some source locations were not retained." }), loaded && sites.length === 0 && _jsx("p", { children: "This relation has no indexed source location." }), sites.length > 0 && _jsx("ul", { children: sites.map(site => _jsx("li", { children: _jsx(Source, { reference: site.reference, label: `${site.path}:${site.line}` }) }, `${site.reference}:${site.role ?? ""}`)) }), error && _jsxs("p", { role: "alert", children: ["Could not load evidence. ", _jsx("button", { onClick: () => load(cursor ?? undefined), children: "Retry" })] }), cursor && !error && !loading && _jsx("button", { onClick: () => load(cursor), children: "Show more" })] });
}
