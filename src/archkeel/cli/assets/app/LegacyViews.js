import { jsx as _jsx, jsxs as _jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
export function useLegacyStory(enter, leave, initialStory) {
    const story = useRef(null);
    const request = useRef(0);
    const [error, setError] = useState(null);
    function showError(reason, retry) {
        setError({ text: reason instanceof Error ? reason.message : "The Story request failed.", retry });
    }
    async function open(id, selection) {
        const current = ++request.current;
        setError(null);
        try {
            const { mountStory } = await import("./legacy-views.js");
            if (current !== request.current)
                return;
            story.current ??= mountStory(() => {
                setError(null);
                enter();
            }, close, showError);
            if (id)
                await story.current.loadStory(id);
            else
                await story.current.showStories(selection);
        }
        catch (reason) {
            if (current === request.current)
                showError(reason, () => open(id, selection));
        }
    }
    function close() {
        ++request.current;
        story.current?.leave();
        setError(null);
        leave();
    }
    useEffect(() => {
        if (initialStory)
            void open(initialStory);
    }, [initialStory]);
    return { open, close, error };
}
export function StoryHost({ active }) {
    return _jsxs("main", { hidden: !active, children: [_jsx("header", { className: "heading", children: _jsx("h1", { id: "view-title", children: "Story library" }) }), _jsx("p", { id: "notice", role: "status" }), _jsxs("div", { className: "workspace", children: [_jsx("div", { className: "canvas-toolbar", children: _jsx("nav", { id: "breadcrumbs", "aria-label": "Story path" }) }), _jsxs("div", { className: "body-grid", children: [_jsx("section", { className: "work-area", children: _jsx("div", { id: "viewport", tabIndex: 0, "aria-label": "Scrollable Story", children: _jsx("div", { id: "canvas", children: _jsx("div", { id: "cards" }) }) }) }), _jsx("aside", { id: "details", "aria-label": "Story evidence", tabIndex: -1 })] }), _jsxs("div", { id: "story-controls", "aria-label": "Story playback", role: "group", hidden: true, children: [_jsx("div", { id: "story-progress", "aria-label": "Story steps" }), _jsx("output", { id: "story-position" }), _jsx("button", { type: "button", id: "story-back", children: "\u2190 Back" }), _jsx("button", { type: "button", id: "story-play", children: "Play story" }), _jsx("button", { type: "button", id: "story-next", children: "Next \u2192" })] })] })] });
}
export function RulesHost({ available, panel }) {
    const [error, setError] = useState(null);
    async function load() {
        setError(null);
        try {
            const { showRules } = await import("./legacy-views.js");
            await showRules();
        }
        catch (reason) {
            setError(reason instanceof Error ? reason.message : "The Rules request failed.");
        }
    }
    return _jsxs("details", { id: "rule-verdicts", ref: panel, hidden: !available, onToggle: event => {
            if (event.currentTarget.open && available)
                void load();
        }, children: [_jsx("summary", { children: "Rules" }), _jsxs("div", { className: "rule-panel", children: [error ? _jsxs("p", { role: "alert", children: [error, " ", _jsx("button", { type: "button", onClick: load, children: "Retry" })] }) : null, _jsx("p", { id: "rule-summary", role: "status" }), _jsx("ul", { id: "rule-rows" }), _jsx("div", { id: "rule-more" })] })] });
}
