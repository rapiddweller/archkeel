import { useMemo, useState } from "react";
import type { FacetId, NeighborFocus } from "./contracts.js";
import { fetchMapPage } from "../api/studio-api.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import { facets, mapScope } from "./workspace-state.js";

export async function loadMapScope(current: StudioItem, active: () => boolean, tree = false, view: MapResponse["view"] = mapScope(current, tree)): Promise<MapResponse | null> {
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

// Resolve the level before offering relationships. A file edge cannot bring files
// back into a component diagram when the current scope owns both.
function isFile(item: StudioItem) {
  return item.kind === "module" || item.kind === "directory" || item.kind === "file_group";
}

export function useMapContents(page: MapResponse | null, selection: StudioItem | null) {
  const [choice, setChoice] = useState<{ parent: string; snapshot: string; files: boolean } | null>(null);
  const files = selection && isFile(selection) ? true : !!choice && choice.parent === page?.parent && choice.snapshot === page.snapshot && choice.files;
  return useMemo(() => {
    if (!page) return { contents: null, levels: null };
    const modules = page.items.filter(isFile).length;
    const components = page.items.length - modules;
    if (!modules || !components) return { contents: page, levels: null };
    const excluded = new Set([...page.items, ...page.groups].filter(item => isFile(item) !== files).map(item => item.id));
    const contents = {
      ...page,
      items: page.items.filter(item => !excluded.has(item.id)),
      groups: page.groups.filter(item => !excluded.has(item.id)),
      edges: page.edges.filter(edge => !excluded.has(edge.source) && !(edge.target && excluded.has(edge.target)) &&
        !(files && edge.kind === "requires")),
    };
    return { contents, levels: { files, modules, components, showFiles: (files: boolean) => setChoice({ parent: page.parent, snapshot: page.snapshot, files }) } };
  }, [page, files]);
}

export function useNeighborFocus(
  initial: NeighborFocus, response: MapResponse | null, facet: FacetId, selected: StudioItem | null, inspectingEdge: boolean,
) {
  const [direction, setDirection] = useState(initial);
  const [previous, setPrevious] = useState<StudioItem | null>(null);
  const item = selected ?? (inspectingEdge ? previous : null);
  if (item !== previous) setPrevious(item);
  const anchor = response && item && [response.items, response.groups, response.stubs]
    .some(items => items.some(entry => entry.id === item.id)) ? item : null;
  const kinds = facets.find(entry => entry.id === facet)?.kinds ?? [];
  const refusal = !anchor ? "Select a card to filter its relationships."
    : !response?.edges.some(edge => edge.drawn && edge.target !== null && kinds.includes(edge.kind))
    ? "No drawn relationships in this facet." : null;
  const neighborFocus: NeighborFocus = refusal ? "all" : direction;
  return { neighborAnchor: anchor, neighborFocus, neighborRefusal: refusal, setNeighborFocus: setDirection };
}
