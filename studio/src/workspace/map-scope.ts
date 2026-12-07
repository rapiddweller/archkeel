import { fetchMapPage } from "../api/studio-api.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import { mapScope } from "./workspace-state.js";

export async function loadMapScope(current: StudioItem, active: () => boolean, tree = false): Promise<MapResponse | null> {
  const view = mapScope(current, tree);
  let scope: MapResponse | undefined;
  let cursor: string | null = null;
  do {
    const page: MapResponse = await fetchMapPage(current.id, view, cursor, 200);
    if (!active()) return null;
    if (scope && (page.snapshot !== scope.snapshot || page.total !== scope.total ||
        page.group_total !== scope.group_total || page.stub_total !== scope.stub_total ||
        page.edge_total !== scope.edge_total)) {
      throw new Error("The map pages do not describe the same snapshot and scope.");
    }
    if (!scope) scope = page;
    else {
      scope.items.push(...page.items);
      scope.groups.push(...page.groups);
      scope.stubs.push(...page.stubs);
      scope.edges.push(...page.edges);
    }
    cursor = page.next_cursor;
  } while (cursor);
  if ((scope.total !== null && scope.items.length !== scope.total) ||
      scope.groups.length !== scope.group_total || scope.stubs.length !== scope.stub_total ||
      scope.edges.length !== scope.edge_total) {
    throw new Error("The map is missing records.");
  }
  const nodes = [...scope.items, ...scope.groups, ...scope.stubs];
  if (new Set(nodes.map(node => node.id)).size !== nodes.length ||
      new Set(scope.edges.map(edge => edge.id)).size !== scope.edges.length) {
    throw new Error("The map repeats a record.");
  }
  return { ...scope, next_cursor: null, scope_complete: true };
}
