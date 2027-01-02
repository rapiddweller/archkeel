import type { ElkNode } from "elkjs";
import type { EdgeBundle, NeighborFocus } from "../workspace/contracts.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import { canExpandInPlace, cardDetails, isOperation } from "./card-details.js";
import { isDenseRelationCount } from "../uml/placement.js";
import { bundleId } from "./relations.js";

type MapPage = Pick<MapResponse, "parent" | "groups" | "items" | "stubs">;
export type LayoutOrientation = "auto" | "lr" | "tb";

const layerWidth = 192;
const layerHeight = 108;

const orthogonal = {
  "elk.algorithm": "layered",
  "elk.direction": "RIGHT",
  "elk.edgeRouting": "ORTHOGONAL",
  "elk.layered.cycleBreaking.strategy": "GREEDY",
  "elk.layered.spacing.nodeNodeBetweenLayers": "56",
  "elk.spacing.nodeNode": "32",
  "elk.spacing.edgeEdge": "4",
  "elk.layered.spacing.edgeEdgeBetweenLayers": "4",
};

// Shared lanes leave more space for cards in dense scopes.
const denseSpacing = {
  "elk.layered.mergeEdges": "true",
  "elk.spacing.edgeEdge": "2",
  "elk.layered.spacing.edgeEdgeBetweenLayers": "2",
  "elk.spacing.portPort": "2",
};

export function pageItems({ groups, items, stubs }: MapPage) {
  const entries = new Map(stubs.map((item) => [item.id, item]));
  for (const item of [...groups, ...items]) entries.set(item.id, item);
  return entries;
}

export function isWithin(entries: ReadonlyMap<string, StudioItem>, groups: ReadonlySet<string>, id: string, focusId: string) {
  const seen = new Set<string>();
  let item = entries.get(id);
  while (item && !seen.has(item.id)) {
    if (item.id === focusId) return true;
    seen.add(item.id);
    const parent = item.layer_group ?? item.parent;
    item = parent && groups.has(parent) ? entries.get(parent) : undefined;
  }
  return false;
}

// Keep even unconnected components reachable while paging a dense set of links.
export function connectionAnchors(lines: readonly EdgeBundle[], items: readonly StudioItem[]) {
  const anchors = new Map<string, { item: StudioItem; count: number }>();
  for (const item of items) {
    anchors.set(item.id, { item, count: 0 });
  }
  for (const { source, target } of lines) {
    for (const item of source.id === target.id ? [source] : [source, target]) {
      const existing = anchors.get(item.id);
      anchors.set(item.id, { item: existing?.item ?? item, count: (existing?.count ?? 0) + 1 });
    }
  }
  return [...anchors.values()].sort((a, b) => b.count - a.count || a.item.name.localeCompare(b.item.name) || a.item.id.localeCompare(b.item.id));
}

export function focusMap<T extends MapPage>(page: T, lines: readonly EdgeBundle[],
  internal: ReadonlyMap<string, readonly EdgeBundle[]>, mode: NeighborFocus, focusId: string | null) {
  if (mode === "all" || !focusId) return { page, lines, internal };
  const entries = pageItems(page);
  const groups = new Set(page.groups.map(group => group.id));
  const matches = ({ source, target }: EdgeBundle) => {
    const inbound = isWithin(entries, groups, target.id, focusId);
    const outbound = isWithin(entries, groups, source.id, focusId);
    return (mode !== "out" && inbound) || (mode !== "in" && outbound);
  };
  const matching = lines.filter(matches);
  const matchedInternal = new Map<string, readonly EdgeBundle[]>();
  for (const [id, bundles] of internal) {
    const selected = bundles.filter(matches);
    if (selected.length) matchedInternal.set(id, selected);
  }
  const keep = new Set(matching.flatMap(({ source, target }) => [source.id, target.id]));
  for (const id of matchedInternal.keys()) keep.add(id);
  keep.add(focusId);
  return { page: restrictPage(page, keep), lines: matching, internal: matchedInternal };
}

function restrictPage<T extends MapPage>(page: T, keep: Set<string>) {
  const entries = pageItems(page);
  const groups = new Set(page.groups.map(group => group.id));
  for (const id of [...keep]) {
    const seen = new Set<string>();
    let item = entries.get(id);
    while (item && !seen.has(item.id)) {
      seen.add(item.id);
      const parent = item.layer_group ?? item.parent;
      if (!parent || !groups.has(parent)) break;
      keep.add(parent);
      item = entries.get(parent);
    }
  }
  return { ...page, groups: page.groups.filter(item => keep.has(item.id)),
    items: page.items.filter(item => keep.has(item.id)), stubs: page.stubs.filter(item => keep.has(item.id)) };
}

// Without links, show a readable section of the selected folder. Never add layout edges.
export function folderSection<T extends MapPage>(page: T, anchor: string, size: number) {
  const current = page.items.find(item => item.id === anchor);
  const siblings = page.items.filter(item => item.parent === current?.parent);
  const index = siblings.findIndex(item => item.id === anchor);
  const start = Math.floor(index / size) * size;
  return restrictPage(page, new Set(siblings.slice(start, start + size).map(item => item.id)));
}

export function groupDepthMap(groups: readonly StudioItem[], parent: string): ReadonlyMap<string, number> {
  const byId = new Map(groups.map(group => [group.id, group]));
  const depths = new Map<string, number>();
  for (const group of groups) {
    let depth = 0;
    const seen = new Set([group.id]);
    let current = group.layer_group ?? group.parent;
    while (current && current !== parent && byId.has(current) && !seen.has(current)) {
      seen.add(current);
      depth += 1;
      const next = byId.get(current);
      current = next?.layer_group ?? next?.parent;
    }
    depths.set(group.id, depth);
  }
  return depths;
}

export function filterCollapsedPage<T extends MapPage>(
  page: T,
  collapsed: ReadonlySet<string>,
  entries: ReadonlyMap<string, StudioItem>,
): T {
  if (!collapsed.size) return page;
  const groupSet = new Set(page.groups.map(group => group.id));
  const hidden = new Set<string>();
  for (const item of [...page.items, ...page.groups]) {
    let current = item.layer_group ?? item.parent;
    const seen = new Set<string>([item.id]);
    while (current && groupSet.has(current) && !seen.has(current)) {
      if (collapsed.has(current)) {
        hidden.add(item.id);
        break;
      }
      seen.add(current);
      current = entries.get(current)?.layer_group ?? entries.get(current)?.parent;
    }
  }
  if (!hidden.size) return page;
  return {
    ...page,
    groups: page.groups.filter(item => !hidden.has(item.id)),
    items: page.items.filter(item => !hidden.has(item.id)),
  };
}

export function searchScopeMatches(
  page: MapPage,
  entries: ReadonlyMap<string, StudioItem>,
  query: string,
  stubEndpoints?: ReadonlyMap<string, string>,
): { matched: Set<string>; direct: string[]; total: number } {
  const matched = new Set<string>();
  const direct: string[] = [];
  const searchable = new Map<string, StudioItem>();
  for (const item of [...page.items, ...page.stubs, ...page.groups]) {
    searchable.set(item.id, item);
  }
  const total = searchable.size;
  const filter = query.trim().toLowerCase();
  if (!filter) return { matched, direct, total };
  const groupSet = new Set(page.groups.map(group => group.id));
  const matches = (item: StudioItem) =>
    [item.name, item.display_name, item.path, item.kind, item.language, ...(item.languages ?? [])]
      .some(value => value?.toLowerCase().includes(filter));
  for (const item of searchable.values()) {
    if (!matches(item)) continue;
    direct.push(item.id);
    matched.add(item.id);
    const renderedEndpoint = stubEndpoints?.get(item.id);
    if (renderedEndpoint) matched.add(renderedEndpoint);
    let current = item.layer_group ?? item.parent;
    const seen = new Set<string>([item.id]);
    while (current && groupSet.has(current) && !seen.has(current)) {
      matched.add(current);
      seen.add(current);
      current = entries.get(current)?.layer_group ?? entries.get(current)?.parent;
    }
  }
  return { matched, direct, total };
}

export interface SearchRevealPlan {
  readonly visibleMatches: number;
  readonly hiddenMatches: number;
  readonly expandGroups: readonly string[];
  readonly exitFocus: boolean;
  readonly fitIds: readonly string[];
}

// Compute which collapsed ancestors and focus slices hide matched items already loaded in scope.
export function planSearchReveal(
  fullPage: MapPage,
  visiblePage: MapPage,
  entries: ReadonlyMap<string, StudioItem>,
  directIds: readonly string[],
  collapsed: ReadonlySet<string>,
  focusedSlice: boolean,
  stubEndpoints?: ReadonlyMap<string, string>,
): SearchRevealPlan {
  const visibleIds = new Set<string>(
    [...visiblePage.items, ...visiblePage.groups, ...visiblePage.stubs].map(item => item.id),
  );
  const groupSet = new Set(fullPage.groups.map(group => group.id));
  const expandSet = new Set<string>();
  let visibleMatches = 0;
  let hiddenMatches = 0;
  for (const id of directIds) {
    const renderedId = stubEndpoints?.get(id) ?? id;
    if (visibleIds.has(id) || visibleIds.has(renderedId)) {
      visibleMatches += 1;
      continue;
    }
    hiddenMatches += 1;
    let current = entries.get(id)?.layer_group ?? entries.get(id)?.parent;
    const seen = new Set<string>([id]);
    while (current && groupSet.has(current) && !seen.has(current)) {
      if (collapsed.has(current)) expandSet.add(current);
      seen.add(current);
      current = entries.get(current)?.layer_group ?? entries.get(current)?.parent;
    }
  }
  const fitSet = new Set<string>();
  for (const id of directIds) {
    const renderedId = stubEndpoints?.get(id);
    if (renderedId) {
      fitSet.add(renderedId);
      // Expanding local collapsed groups can unbundle layer stubs back to their original stub ID.
      if (expandSet.size > 0) fitSet.add(id);
    } else {
      fitSet.add(id);
    }
  }
  return {
    visibleMatches,
    hiddenMatches,
    expandGroups: [...expandSet],
    exitFocus: focusedSlice && hiddenMatches > 0,
    fitIds: [...fitSet],
  };
}

export function buildLayoutGraph(page: MapPage, relations: readonly EdgeBundle[],
  collapsed: ReadonlySet<string> = new Set(), narrow = false, overview = false,
  orientation: LayoutOrientation = "auto"): { graph: ElkNode; vertical: boolean } {
  const groups = new Set(page.groups.map((group) => group.id));
  const byParent = new Map<string, StudioItem[]>();
  const entries = pageItems(page);
  const outside = new Set(page.stubs.map(item => item.id));
  const compact = collapsed.size > 0 || outside.size > 1;
  const dense = isDenseRelationCount(relations.length) ? denseSpacing : {};
  function visualParent(item: StudioItem | undefined) {
    return item?.layer_group ?? item?.parent;
  }
  function groupParent(item: StudioItem) {
    // A group with a missing or cyclic parent still has a place on this page.
    const seen = new Set([item.id]);
    const direct = visualParent(item);
    for (let parent = direct; parent && groups.has(parent); parent = visualParent(entries.get(parent))) {
      if (seen.has(parent)) return page.parent;
      seen.add(parent);
    }
    return direct && groups.has(direct) ? direct : page.parent;
  }
  const ordered = [...entries.values()].sort((a, b) =>
    (b.layer_rank ?? -1) - (a.layer_rank ?? -1) || a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
  for (const item of ordered) {
    const owner = groupParent(item);
    const siblings = byParent.get(owner) ?? [];
    siblings.push(item);
    byParent.set(owner, siblings);
  }
  const rootItems = byParent.get(page.parent) ?? [];
  const aspectRatio = narrow ? "0.6" : "2.3";
  const ranked = rootItems.filter(item => groups.has(item.id) && item.kind === "layer" && item.layer_rank != null);
  const autoVertical = ranked.length > 0;
  const vertical = orientation === "tb" ? true : orientation === "lr" ? false : autoVertical;
  const forcedDirection = orientation === "tb" ? "DOWN" : orientation === "lr" ? "RIGHT" : null;
  // Without edges, ELK places all siblings on one rank perpendicular to `elk.direction`
  // (`DOWN` arranges a horizontal row; `RIGHT` arranges a vertical column).
  const unlinkedDirection = orientation === "lr" ? "DOWN" : orientation === "tb" ? "RIGHT" : null;
  const partitioned = ranked.length > 0;
  const partitions = new Map(ranked.map((item, index) => [item.id, index]));
  // Wrap unranked root items into rows of 4 so a wide unlayered footer never pushes the ranked layers off-screen.
  const unrankedPartitions = new Map<string, number>();
  if (partitioned) {
    let unrankedIndex = 0;
    for (const item of rootItems) {
      if (partitions.has(item.id)) continue;
      unrankedPartitions.set(item.id, ranked.length + Math.floor(unrankedIndex / 4));
      unrankedIndex++;
    }
  }
  // With no links, ELK puts siblings on one rank. A small system reads across,
  // larger scopes read down. Explicit LR/TB translates to ELK's perpendicular unlinked rank.
  const unlinked = {
    ...orthogonal,
    "elk.direction": unlinkedDirection ?? (!narrow && rootItems.length <= 4 && !groups.size ? "DOWN" : "RIGHT"),
    "elk.separateConnectedComponents": "false",
    "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
    "elk.spacing.nodeNode": "40",
  };
  function branch(parent: string): ElkNode[] {
    return (byParent.get(parent) ?? []).map((item) => {
      const partition: Record<string, string> = partitioned && parent === page.parent ? {
        "elk.partitioning.partition": String(partitions.get(item.id) ?? unrankedPartitions.get(item.id) ?? ranked.length),
      } : {};
      if (groups.has(item.id)) {
        const isCollapsed = collapsed.has(item.id);
        const layer = item.kind === "layer" && isCollapsed;
        const isLayer = item.kind === "layer";
        const width = layer ? layerWidth : isLayer ? 258 : 316;
        const height = layer ? layerHeight : isCollapsed ? 92 : 62;
        const children = isCollapsed ? [] : branch(item.id);
        // ELK reads a compound node's minimum size before it rotates the layout.
        const minimum = vertical && children.length ? `(${height},${width})` : `(${width},${height})`;
        const top = isCollapsed ? height : isLayer ? (vertical ? 50 : 61) : 92;
        const bottom = vertical ? 14 : 24;
        const effectiveGroupDirection = relations.length || partitioned ? forcedDirection : unlinkedDirection;
        const groupDirection = effectiveGroupDirection ? { "elk.direction": effectiveGroupDirection } : {};
        return {
          id: item.id, width, height, children,
          layoutOptions: {
            ...(relations.length || vertical ? dense : unlinked),
            ...(item.kind === "directory" && relations.length ? {
              ...orthogonal, "elk.layered.spacing.nodeNodeBetweenLayers": narrow ? "54" : "92",
            } : {}),
            ...groupDirection,
            ...partition,
            "elk.nodeSize.constraints": "MINIMUM_SIZE",
            "elk.nodeSize.minimum": minimum,
            "elk.padding": `[top=${top},left=24,bottom=${bottom},right=24]`,
          },
        };
      }
      if (item.kind === "component" && outside.has(item.id)) return { id: item.id, width: 210, height: 82, layoutOptions: partition };
      const expandableCard = canExpandInPlace(item, outside.has(item.id));
      if (item.kind === "component") {
        const height = item.responsibilities?.length ? 162
          : item.is_planned || (item.public_names?.length ?? 0) > 1 ? 108 : 88;
        return {
          id: item.id,
          width: narrow ? 232 : 284,
          height: height + (item.declared_interfaces?.count ? 18 : 0) + (expandableCard ? 24 : 0),
          layoutOptions: partition,
        };
      }
      const detail = cardDetails(item).join(" · ");
      const wide = isOperation(item) || item.annotation !== undefined;
      if (item.module && !outside.has(item.id)) return { id: item.id, width: narrow ? 190 : 234,
        height: item.kind === "class" ? 138 : wide || detail ? 90 : 68, layoutOptions: partition };
      if (item.kind === "module" || item.kind === "directory" || item.kind === "file_group") {
        const measured = !outside.has(item.id) && (item.physical_lines || item.import_targets);
        if (overview) return { id: item.id, width: expandableCard ? 196 : 176, height: (measured ? 94 : 72) + (expandableCard ? 24 : 0) };
        return { id: item.id, width: narrow ? (measured ? 202 : 162) : 242,
          height: (groups.has(parent) ? 70 : 82) + (measured ? 20 : 0) + (expandableCard ? 24 : 0), layoutOptions: partition };
      }
      if (item.kind === "part" && expandableCard) {
        return { id: item.id, width: narrow ? 202 : 220, height: 96, layoutOptions: partition };
      }
      if (compact && !wide) return { id: item.id, width: outside.has(item.id) ? 128 : 158, height: 58, layoutOptions: partition };
      return { id: item.id, width: wide ? 388 : 180, height: wide ? 52 + 16 * Math.ceil(detail.length / 46) : 68,
        layoutOptions: partition };
    });
  }
  const interfaceGap = Math.max(page.items.some(item => item.kind === "module" || item.kind === "directory") ? 96 : compact ? 31 : 56, ...relations.filter(({ kind }) => kind === "interface")
    .map(({ relations }) => Math.min(290, 40 + (relations[0].title?.length ?? 18) * 7)));
  const useCompound = groups.size > 0 || !overview;
  const rootOptions: Record<string, string> = partitioned ? {
    ...orthogonal,
    "elk.direction": forcedDirection ?? "DOWN",
    "elk.hierarchyHandling": "INCLUDE_CHILDREN",
    "elk.partitioning.activate": "true",
    "elk.separateConnectedComponents": "false",
    "elk.layered.spacing.nodeNodeBetweenLayers": "18",
    "elk.layered.spacing.edgeNodeBetweenLayers": "4",
    ...dense,
  } : relations.length ? {
    ...orthogonal,
    "elk.direction": forcedDirection ?? "RIGHT",
    // Compound routing prevents ELK from packing isolated cards into rows.
    ...(overview && !groups.size ? { "elk.aspectRatio": aspectRatio } : { "elk.hierarchyHandling": "INCLUDE_CHILDREN" }),
    "elk.layered.spacing.nodeNodeBetweenLayers": overview ? "64" : String(interfaceGap),
    ...dense,
    ...(overview ? {
      "elk.spacing.nodeNode": "24", "elk.spacing.edgeNode": "22", "elk.spacing.edgeEdge": "16",
      "elk.layered.spacing.edgeNodeBetweenLayers": "20",
    } : {}),
  } : overview && !useCompound && !forcedDirection ? {
    "elk.algorithm": "box", "elk.aspectRatio": aspectRatio,
  } : unlinked;
  const graph: ElkNode = {
    id: entries.has(page.parent) ? JSON.stringify(["canvas", page.parent]) : page.parent,
    layoutOptions: rootOptions,
    children: branch(page.parent),
    edges: relations.map(bundle => ({ id: bundleId(bundle), sources: [bundle.source.id], targets: [bundle.target.id] })),
  };
  return { graph, vertical };
}
