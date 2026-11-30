import { draftStory } from "./studio-api.js";
import { element } from "./studio-dom.js";
import { state } from "./studio-state.js";
import type { CheckedStory } from "./explorer-story-types.js";

export function storyChatPanel(
  story: string | null | undefined,
  selection: string | null,
  { openCheckedStory, stopStoryPlayback }: {
    openCheckedStory(story: CheckedStory): Promise<void> | undefined;
    stopStoryPlayback(): void;
  },
) {
  const panel = element("details", "", "story-chat");
  panel.append(element("summary", story ? "Revise story with chat" : selection ? "Explain flow with Codex" : "Draft a story with chat"));
  panel.addEventListener("toggle", () => { if (panel.open) stopStoryPlayback(); });
  panel.append(element("p", "Sends your question, relevant symbols and calls, and the story template "
    + "if present to the Codex account signed in on this computer."
    + (story ? " It also sends this checked story and saves the revision as a new story." : "")));
  const form = element("form", "");
  const label = element("label", story ? "What should change?" : "What story should Studio draft?");
  const prompt = element("textarea", "");
  prompt.required = true;
  prompt.maxLength = 2000;
  prompt.rows = 3;
  label.append(prompt);
  const send = element("button", "Send to Codex");
  const status = element("p", "");
  status.setAttribute("role", "status");
  form.append(label, send, status);
  panel.append(form);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const text = prompt.value.trim();
    if (!text) return;
    const request = state.request;
    send.disabled = true;
    status.textContent = "Drafting and checking story…";
    try {
      const body: { prompt: string; element?: string; story?: string } = { prompt: text };
      if (selection) body.element = selection;
      if (story) body.story = story;
      const result = await draftStory(body);
      if (state.request === request) await openCheckedStory(result);
    } catch (error) {
      status.textContent = error instanceof Error ? error.message : "Story drafting failed.";
    } finally {
      send.disabled = false;
    }
  });
  return panel;
}
