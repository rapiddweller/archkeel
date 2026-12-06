import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { useState } from "react";
import { fetchSource } from "../studio-api.js";
const LIMIT = 32;
export function Source({ reference, label }) {
    const [excerpt, setExcerpt] = useState(null);
    const [loading, setLoading] = useState(false);
    const [requestedStart, setRequestedStart] = useState();
    const [error, setError] = useState(false);
    const load = async (start) => {
        setRequestedStart(start);
        setLoading(true);
        setError(false);
        try {
            setExcerpt(await fetchSource(reference, LIMIT, start));
        }
        catch {
            setError(true);
        }
        finally {
            setLoading(false);
        }
    };
    return _jsxs("section", { className: "source", children: [!excerpt && !error && !label && _jsx("p", { className: "inspector-muted", children: "Not loaded" }), (!excerpt || label) && _jsx("button", { disabled: loading, onClick: () => void load(), children: label ?? "Open source" }), loading && _jsx("p", { children: "Loading\u2026" }), error && _jsxs("p", { role: "alert", children: ["Unknown: Could not load source. ", _jsx("button", { onClick: () => void load(requestedStart), children: "Retry" })] }), excerpt && _jsxs(_Fragment, { children: [_jsx("h2", { children: excerpt.path }), _jsx("pre", { children: excerpt.lines.map((line, index) => {
                            const number = excerpt.start + index;
                            return _jsxs("span", { className: number === excerpt.line ? "marked" : undefined, children: [number, ": ", line, excerpt.truncated_lines?.includes(number) ? " …" : "", "\n"] }, number);
                        }) }), excerpt.start > 1 && _jsx("button", { disabled: loading, onClick: () => void load(Math.max(1, excerpt.start - LIMIT)), children: "Previous" }), excerpt.lines.length === LIMIT && _jsx("button", { disabled: loading, onClick: () => void load(excerpt.start + LIMIT), children: "Next" })] })] });
}
