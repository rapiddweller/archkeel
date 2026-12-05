import { canvas, get, showError, viewport } from "./studio-dom.js";
import { state, system } from "./studio-state.js";
import { createExplorer, showRules } from "./explorer.js";
import { bindMap, mapSearchArgs } from "./explorer-map.js";
import { zoomMap } from "./explorer-map-layout.js";
import { createNavigation } from "./explorer-navigation.js";
import { loadArtifact } from "./explorer-artifact.js";
import { createStory } from "./explorer-story.js";
const explorer = createExplorer({
    showScope: (ancestors) => showScope(ancestors),
    stopStoryPlayback: () => story.stopStoryPlayback(),
    reopenStory: () => story.reopenStory(),
    showStory: (id, index) => story.showStory(id, index),
    storyChat: (item) => story.storyChat(null, item),
});
const story = createStory(explorer);
const { showScope, changePage } = createNavigation(explorer, story.stopStoryPlayback);
const { drawArrows } = explorer;
const scales = [75, 100, 125, 150];
function zoom(delta, whole = false) {
    if (zoomMap(delta, whole))
        return;
    state.zoom = delta ? Math.max(0, Math.min(scales.length - 1, state.zoom + delta)) : 1;
    canvas.dataset.zoom = String(scales[state.zoom]);
    get("zoom-level").textContent = scales[state.zoom] + "%";
    get("zoom-out").disabled = state.zoom === 0;
    get("zoom-in").disabled = state.zoom === scales.length - 1;
    if (!delta)
        viewport.scrollTo(0, 0);
    drawArrows();
}
get("zoom-out").addEventListener("click", () => zoom(-1));
get("zoom-in").addEventListener("click", () => zoom(1));
get("zoom-fit").addEventListener("click", () => zoom(0, true));
viewport.addEventListener("keydown", (event) => {
    if (event.target !== viewport)
        return;
    if (event.key === "Escape" && state.ancestors.length > 1) {
        showScope(state.ancestors.slice(0, -1)).catch(showError);
        return;
    }
    const keys = { "+": 1, "=": 1, "-": -1, "0": 0 };
    if (!(event.key in keys))
        return;
    event.preventDefault();
    zoom(keys[event.key]);
});
let drag = null;
viewport.addEventListener("pointerdown", (event) => {
    if (event.pointerType !== "mouse" || event.button !== 0 ||
        (event.target instanceof Element && event.target.closest("button,a,summary,pre,.edge-hit,.react-flow,[role=button]")))
        return;
    drag = [event.clientX + viewport.scrollLeft, event.clientY + viewport.scrollTop];
    viewport.dataset.panning = "";
    viewport.setPointerCapture(event.pointerId);
});
viewport.addEventListener("pointermove", (event) => {
    if (drag)
        viewport.scrollTo(drag[0] - event.clientX, drag[1] - event.clientY);
});
viewport.addEventListener("lostpointercapture", () => {
    drag = null;
    delete viewport.dataset.panning;
});
get("map").addEventListener("click", () => showScope([system]).catch(showError));
const rulePanel = get("rule-verdicts");
function loadOpenRules() {
    if (rulePanel.hasAttribute("open"))
        showRules().catch(showError);
}
rulePanel.addEventListener("toggle", loadOpenRules);
loadOpenRules();
get("search-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const query = get("search").value.trim();
    if (query)
        showScope(mapSearchArgs(state.ancestors.at(-1).id, query).parent ? state.ancestors : [system], query).catch(showError);
});
get("more").addEventListener("click", () => changePage(true).catch(showError));
get("previous").addEventListener("click", () => changePage(false).catch(showError));
get("theme").addEventListener("click", () => {
    const dark = document.documentElement.dataset.theme === "dark";
    document.documentElement.dataset.theme = dark ? "light" : "dark";
    get("theme").textContent = dark ? "☾" : "☼";
    get("theme").setAttribute("aria-label", "Switch to " + (dark ? "dark" : "light") + " theme");
});
story.bind();
bindMap(showScope);
new ResizeObserver(drawArrows).observe(canvas);
const initialStory = new URLSearchParams(location.search).get("story");
loadArtifact().then(() => initialStory ? story.loadStory(initialStory) : showScope([system])).catch(showError);
