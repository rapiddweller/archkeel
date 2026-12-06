import { jsx as _jsx, jsxs as _jsxs } from "react/jsx-runtime";
import { useState } from "react";
import { KIND_NOTE, PAGE_SIZE, surface, surfaceCount } from "./view-model.js";
export function Surface({ item }) {
    const [query, setQuery] = useState("");
    const [limit, setLimit] = useState(PAGE_SIZE);
    const result = surface(item, query, limit);
    if (item.public_names === undefined && item.public === undefined)
        return _jsxs("details", { children: [_jsx("summary", { children: "Declared public surface" }), _jsx("p", { children: "Unknown: Public names are not published." })] });
    return _jsxs("details", { open: true, children: [_jsxs("summary", { children: ["Declared public surface (", result.total, ")"] }), _jsxs("label", { children: ["Search exported symbols ", _jsx("input", { "aria-label": "Search exported symbols", value: query, onChange: event => {
                            setQuery(event.target.value);
                            setLimit(PAGE_SIZE);
                        } })] }), _jsx("p", { className: "inspector-muted", children: KIND_NOTE }), _jsx("p", { children: surfaceCount(result.matches, result.total) }), result.matches === 0 ? _jsx("p", { children: "No match" }) : _jsx("ul", { children: result.items.map(name => _jsxs("li", { children: [_jsx("span", { children: name.display_name }), name.identity !== name.display_name && _jsx("div", { children: name.identity })] }, name.identity)) }), result.items.length < result.matches && _jsx("button", { onClick: () => setLimit(limit + PAGE_SIZE), children: "Show more" })] });
}
export function Planned({ names }) {
    const [limit, setLimit] = useState(PAGE_SIZE);
    return _jsxs("details", { children: [_jsxs("summary", { children: ["Planned public surface (", names.length, ")"] }), _jsx("ul", { children: names.slice(0, limit).map((name, index) => _jsx("li", { children: name }, `${name}:${index}`)) }), limit < names.length && _jsx("button", { onClick: () => setLimit(limit + PAGE_SIZE), children: "Show more" })] });
}
