import { createEvidenceView } from "../explorer-evidence.js";
import { showRules } from "../explorer-rules.js";
import { createStory } from "../explorer-story.js";
import { cards, details, get, notice, setStoryLink, showError } from "../studio-dom.js";
import { state } from "../studio-state.js";
export { showRules };
export function mountStory(enterStory, backToArchitecture, showStartupError) {
    const { showEvidence, showSource } = createEvidenceView({
        openInspector: () => { details.hidden = false; },
        stopStoryPlayback: () => story.stopStoryPlayback(),
        reopenStory: () => story.reopenStory(),
        showStory: (id, index) => story.showStory(id, index),
        backToScope: async () => backToArchitecture(),
    });
    let active = false;
    const story = createStory({
        enterStory() {
            active = true;
            enterStory();
        },
        showError(error, retry) {
            if (active)
                showError(error, retry);
            else
                showStartupError(error, retry);
        },
        showEvidence, showSource,
    });
    story.bind();
    return {
        showStories: story.showStories,
        loadStory: story.loadStory,
        leave() {
            active = false;
            ++state.request;
            story.stopStoryPlayback();
            // The Story key handler reads this flag even while the Story host is hidden.
            get("story-controls").hidden = true;
            for (const slot of [cards, details, notice, get("breadcrumbs"), get("story-progress"), get("story-position")]) {
                slot.replaceChildren();
            }
            setStoryLink(null);
        },
    };
}
