import { useEffect, useMemo, useState } from "react";
import type { FacetId, NeighborFocus, Workspace } from "./contracts.js";
import { fetchMapPage } from "../api/studio-api.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import { facets, mapScope, system } from "./workspace-state.js";

export async function loadMapScope(current: StudioItem, active: () => boolean, discovery = false): Promise<MapResponse | null> {
  const view = mapScope(current, discovery);
  let scope: MapResponse | undefined;
  let cursor: string | null = null;
  do {
    const page: MapResponse = await fetchMapPage(current.id, view, cursor, 200);
    if (!active()) return null;
    if (scope && (page.snapshot !== scope.snapshot || page.total !== scope.total || page.module_total !== scope.module_total ||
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

function useDiscoveryInventory(page: MapResponse | null) {
  const [state, setState] = useState<{
    page: MapResponse; inventory: MapResponse | null; error: string | null; focus: string | null;
  } | null>(null);
  const current = state?.page === page ? state : null;
  const flat = page && !page.scope_truncated && page.items.every(item => item.kind === "module") &&
    (page.module_total === null || page.module_total === page.items.length);
  const inventory = flat ? page : current?.inventory ?? null;
  const loading = !!current && !inventory && !current.error;
  useEffect(() => {
    if (!page || !loading) return;
    let active = true;
    void loadMapScope(system, () => active).then(data => {
      if (!active || !data) return;
      if (data.snapshot !== page.snapshot || data.scope_truncated ||
          (page.module_total !== null && data.items.length !== page.module_total) ||
          !data.items.every(item => item.kind === "module")) {
        throw new Error("The inventory does not match the system overview.");
      }
      setState(previous => previous?.page === page ? { ...previous, inventory: data } : previous);
    }).catch(error => {
      if (active) {
        setState({ page, inventory: null, focus: null, error: error instanceof Error ? error.message : "Cannot load modules." });
      }
    });
    return () => { active = false; };
  }, [page, loading]);
  if (!page) return null;
  const focus = current?.focus ?? null;
  return {
    kind: "discovery" as const, inventory, error: current?.error ?? null, files: !!focus && !!inventory, focus,
    load() {
      if (!inventory && !loading) setState({ page, inventory: null, error: null, focus: null });
    },
    focusFile(id: string | null) {
      setState({ page, inventory, error: null, focus: id });
    },
  };
}

export function useMapContents(page: MapResponse | null, selection: StudioItem | null, kind: Workspace["artifact"]):
  { contents: MapResponse | null; levels: Workspace["levels"] } {
  const discovery = useDiscoveryInventory(kind === "discovery" && page?.parent === system.id &&
    page.view === "hierarchy" && page.items.every(isFile) ? page : null);
  const [choice, setChoice] = useState<{ parent: string; snapshot: string; files: boolean } | null>(null);
  const files = selection && isFile(selection) ? true : !!choice && choice.parent === page?.parent && choice.snapshot === page.snapshot && choice.files;
  const scope = useMemo(() => {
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
    return { contents, levels: { kind: "component" as const, files, modules, components, showFiles: (files: boolean) => setChoice({ parent: page.parent, snapshot: page.snapshot, files }) } };
  }, [page, files]);
  return discovery ? { contents: discovery.files ? discovery.inventory : page, levels: discovery } : scope;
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
