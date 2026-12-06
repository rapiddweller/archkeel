import { system } from "./app/workspace-state.js";
export const state = {
    request: 0, hops: [], storyIndex: -1,
};
export const known = new Map([[system.id, system]]);
export function label(id) {
    return known.get(id)?.name ?? id;
}
