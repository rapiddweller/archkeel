import { jsx as _jsx, jsxs as _jsxs, Fragment as _Fragment } from "react/jsx-runtime";
import { Fragment, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Inspector } from "../inspector/index.js";
import { Whiteboard } from "../whiteboard/index.js";
import { fetchArtifact } from "../studio-api.js";
import { RulesHost, StoryHost, useLegacyStory } from "./LegacyViews.js";
import { Search } from "./Search.js";
import { canOpenScope, facetRefusal, facets } from "./workspace-state.js";
import { useWorkspace } from "./workspace.js";
export function App() {
    const [request, setRequest] = useState({ status: "loading" });
    useEffect(() => {
        if (request.status !== "loading")
            return;
        let active = true;
        void fetchArtifact().then(artifact => { if (active)
            setRequest({ status: "ready", artifact }); }, (error) => {
            if (active)
                setRequest({
                    status: "error", message: error instanceof Error ? error.message : "The artifact request failed.",
                });
        });
        return () => { active = false; };
    }, [request]);
    if (request.status === "ready")
        return _jsx(Studio, { artifact: request.artifact });
    return _jsxs("main", { children: [_jsx("h1", { children: "ArchKeel Explorer" }), request.status === "loading" ? _jsx("p", { role: "status", children: "Loading artifact\u2026" })
                : _jsxs("p", { role: "alert", children: [request.message, " ", _jsx("button", { type: "button", onClick: () => setRequest({ status: "loading" }), children: "Retry" })] })] });
}
function Studio({ artifact }) {
    const target = artifact.kind === "target";
    const [initialStory] = useState(() => target ? null : new URLSearchParams(location.search).get("story"));
    const [showArchitecture, setShowArchitecture] = useState(initialStory === null);
    const [storyActive, setStoryActive] = useState(false);
    const [dark, setDark] = useState(document.documentElement.dataset.theme === "dark");
    const [detailsOpen, setDetailsOpen] = useState(false);
    const details = useRef(null);
    const rules = useRef(null);
    const workspace = useWorkspace(artifact.kind, showArchitecture && !storyActive);
    const story = useLegacyStory(() => {
        if (rules.current)
            rules.current.open = false;
        flushSync(() => setStoryActive(true));
    }, () => {
        setStoryActive(false);
        setShowArchitecture(true);
    }, initialStory);
    const { response, scope, status, error, facet, selection, edge, bundle } = workspace;
    const current = scope.at(-1);
    const coverage = response?.coverage;
    const observedOnly = coverage?.observed_only === true;
    const verified = artifact.kind === "verification" && !observedOnly;
    const revision = artifact.contract_revision?.replace(/^[a-z0-9]+:/, "").slice(0, 8);
    const incomplete = !target && response && (coverage?.complete !== true || coverage.truncated === true);
    const scopeState = status === "ready" ? "complete" : status === "error" ? "partial" : "loading";
    const children = [...(response?.groups ?? []), ...(response?.items ?? [])]
        .filter(item => item.parent === current?.id && canOpenScope(item));
    function open(item) {
        workspace.open(item);
        if (!canOpenScope(item))
            setDetailsOpen(true);
    }
    function changeTheme() {
        document.documentElement.dataset.theme = dark ? "light" : "dark";
        setDark(!dark);
    }
    return _jsxs(_Fragment, { children: [_jsxs("header", { className: "bar", children: [_jsxs("strong", { children: ["ArchKeel ", _jsx("span", { children: "/" }), " Explorer"] }), _jsxs("nav", { "aria-label": "Views", children: [_jsx("button", { type: "button", id: "map", "aria-pressed": !storyActive, onClick: () => {
                                    story.close();
                                    if (rules.current)
                                        rules.current.open = false;
                                    workspace.up(0);
                                }, children: "Architecture" }), _jsx("button", { type: "button", id: "story", hidden: target, "aria-pressed": storyActive, onClick: () => void story.open(null, storyActive ? undefined : selection?.id ?? null), children: "Story" }), _jsx("a", { id: "native-report", href: "/report", hidden: !verified, children: "Native report" }), _jsx(RulesHost, { available: verified, panel: rules }), _jsx("button", { type: "button", id: "theme", onClick: changeTheme, "aria-label": dark ? "Switch to light theme" : "Switch to dark theme", children: dark ? "☼" : "☾" })] })] }), _jsxs("main", { className: "studio-main", hidden: storyActive, children: [_jsxs("header", { className: "heading", children: [_jsx("h1", { children: "Architecture whiteboard" }), _jsx("p", { id: "overview", children: artifact.kind === "discovery" ? "Discovery · Observed structure"
                                    : verified ? "Verification" : null }), _jsx("span", { className: "arrow-key", children: "Importer \u2192 imported module \u00B7 Caller \u2192 callee" })] }), _jsxs("p", { id: "artifact-banner", role: "note", hidden: !target, children: ["Target architecture - ", revision ? `contract revision ${revision} - ` : "", "no source verification"] }), _jsxs("p", { id: "architecture-notice", role: "status", "data-scope-state": scopeState, children: [showArchitecture && status === "loading" ? "Loading scope…" : null, error ? _jsxs(_Fragment, { children: [error, " ", _jsx("button", { type: "button", onClick: workspace.retry, children: "Retry" })] }) : null, incomplete ? " Snapshot coverage incomplete or unknown; connections may be missing." : null, response?.scope_truncated && response.module_total != null
                                ? ` ${response.module_total.toLocaleString()} indexed modules · Search this scope to find any module.` : null] }), story.error ? _jsxs("p", { id: "story-startup-error", role: "alert", children: [story.error.text, " ", story.error.retry ?
                                _jsx("button", { type: "button", onClick: () => void story.error?.retry?.(), children: "Retry Story" }) : null] }) : null, _jsxs("div", { className: "workspace studio-workspace", children: [_jsx("nav", { id: "scope-breadcrumbs", "aria-label": "Current scope", children: scope.map((item, index) => _jsxs(Fragment, { children: [index ? _jsx("span", { className: "muted", "aria-hidden": "true", children: "/" }) : null, index === scope.length - 1
                                            ? _jsx("strong", { "aria-current": "page", children: item.display_name ?? item.name })
                                            : _jsx("button", { type: "button", onClick: () => workspace.up(index), children: item.display_name ?? item.name })] }, item.id)) }), _jsxs("div", { className: "studio-toolbar", children: [_jsx("div", { id: "map-facets", role: "group", "aria-label": "Relations shown on the map", children: facets.map(({ id, label }) => {
                                            const refusal = facetRefusal(id, artifact.kind, observedOnly);
                                            return _jsx("button", { type: "button", "data-facet": id, "aria-pressed": facet === id, title: refusal ?? (id === "diff" ? "Diff is shown in the Native report" : `Show ${label.toLowerCase()} relations`), disabled: refusal !== null, onClick: () => {
                                                    if (id === "diff")
                                                        location.assign("/report");
                                                    else
                                                        workspace.setFacet(id);
                                                }, children: label }, id);
                                        }) }), _jsx(Search, { parent: response?.scope_truncated ? response.parent : undefined, onOpen: open, onSelect: item => { workspace.select(item); setDetailsOpen(true); } }, response?.parent), children.length ? _jsxs("details", { className: "scope-children", children: [_jsx("summary", { children: "Open scope" }), _jsx("ul", { children: children.map(item => _jsx("li", { children: _jsx("button", { type: "button", onClick: () => workspace.open(item), children: item.display_name ?? item.name }) }, item.id)) })] }) : null, _jsx("button", { type: "button", id: "inspector-toggle", "aria-controls": "selection-details", "aria-pressed": detailsOpen, onClick: () => {
                                            flushSync(() => setDetailsOpen(!detailsOpen));
                                            if (!detailsOpen)
                                                details.current?.focus({ preventScroll: true });
                                        }, children: "Details" })] }), _jsxs("div", { className: "studio-work-area", onKeyDown: event => {
                                    if (event.key === "Escape" && scope.length > 1)
                                        workspace.up(scope.length - 2);
                                }, children: [_jsx("section", { "aria-label": "Architecture diagram", className: "studio-whiteboard", "aria-busy": status === "loading", children: response ? _jsx(Whiteboard, { response: response, artifact: artifact.kind, facet: facet, selectedId: selection?.id ?? null, onSelect: workspace.select, onOpen: open, onSelectEdge: edge => { workspace.selectEdge(edge); setDetailsOpen(true); }, onSelectBundle: next => { workspace.selectBundle(next); setDetailsOpen(true); } }, `${response.snapshot}:${response.parent}`) : null }), _jsx("aside", { id: "selection-details", "aria-label": "Selection details", tabIndex: -1, ref: details, hidden: !detailsOpen, children: response && detailsOpen ? _jsx(Inspector, { item: selection, edge: edge, bundle: bundle, artifact: artifact.kind, response: response, onOpen: open, onSelect: workspace.select }) : null })] })] })] }), _jsx(StoryHost, { active: storyActive })] });
}
