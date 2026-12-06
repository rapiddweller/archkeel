import { system } from "./app/workspace-state.js";
import type { StoryHop } from "./explorer-story-types.js";

interface State {
  request: number;
  hops: StoryHop[];
  storyIndex: number;
}
export const state: State = {
  request: 0, hops: [], storyIndex: -1,
};

export const known = new Map([[system.id, system]]);

export function label(id: string) {
  return known.get(id)?.name ?? id;
}
