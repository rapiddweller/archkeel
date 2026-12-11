import type { ElkNode } from "elkjs";
import type { EdgeBundle, NeighborFocus } from "../workspace/contracts.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import { cardDetails, isOperation } from "./card-details.js";
import { bundleId } from "./relations.js";
import type { PlacedNode, Route } from "../uml/placement.js";

type MapPage = Pick<MapResponse, "parent" | "groups" | "items" | "stubs">;

const packingGap = 18;
const packing = {
  "elk.algorithm": "rectpacking",
  "elk.rectpacking.trybox": "false",
  "elk.rectpacking.widthApproximation.optimizationGoal": "ASPECT_RATIO",
  "elk.rectpacking.orderBySize": "true",
  "elk.aspectRatio": "1.85",
  "elk.spacing.nodeNode": String(packingGap),
};

const layerWidth = 192;
const layerHeight = 108;

const orthogonal = {
  "elk.algorithm": "layered",
  "elk.direction": "RIGHT",
  "elk.edgeRouting": "ORTHOGONAL",
  "elk.layered.cycleBreaking.strategy": "GREEDY",
  "elk.layered.spacing.nodeNodeBetweenLayers": "56",
  "elk.spacing.nodeNode": "16",
  "elk.spacing.edgeEdge": "4",
  "elk.layered.spacing.edgeEdgeBetweenLayers": "4",
};

export const denseRelationLimit = 32;
const packedRelationLimit = 100;
const packedCardMinimum = 24;
const packedGap = 16;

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

// Rank only published endpoints. The default focus is a navigation choice, never an ownership claim.
export function connectionAnchors(lines: readonly EdgeBundle[]) {
  const anchors = new Map<string, { item: StudioItem; count: number }>();
  for (const { source, target } of lines) {
    for (const item of source.id === target.id ? [source] : [source, target]) {
      const existing = anchors.get(item.id);
      if (existing) existing.count++;
      else anchors.set(item.id, { item, count: 1 });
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
  return { page: { ...page, groups: page.groups.filter(item => keep.has(item.id)),
    items: page.items.filter(item => keep.has(item.id)), stubs: page.stubs.filter(item => keep.has(item.id)) },
  lines: matching, internal: matchedInternal };
}

export function packMap({ groups, items }: MapPage, relationCount: number) {
  return groups.length === 0 && items.length >= packedCardMinimum && relationCount > packedRelationLimit &&
    items.every(item => item.kind === "component" || item.kind === "module");
}

export function buildLayoutGraph(page: MapPage, relations: readonly EdgeBundle[],
  collapsed: ReadonlySet<string> = new Set(), narrow = false, reading = false): { graph: ElkNode; vertical: boolean } {
  const groups = new Set(page.groups.map((group) => group.id));
  const byParent = new Map<string, StudioItem[]>();
  const entries = pageItems(page);
  const outside = new Set(page.stubs.map(item => item.id));
  const packed = packMap(page, relations.length);
  const compact = collapsed.size > 0 || outside.size > 1;
  const routed = packed ? [] : relations;
  const dense = routed.length > denseRelationLimit ? denseSpacing : {};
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
  const ranked = rootItems.filter(item => groups.has(item.id) && item.kind === "layer" && item.layer_rank != null);
  const vertical = ranked.length > 0;
  const partitions = new Map(ranked.map((item, index) => [item.id, index]));
  // Wrap unranked root items into rows of 4 so a wide unlayered footer never pushes the ranked layers off-screen.
  const unrankedPartitions = new Map<string, number>();
  if (vertical) {
    let unrankedIndex = 0;
    for (const item of rootItems) {
      if (partitions.has(item.id)) continue;
      unrankedPartitions.set(item.id, ranked.length + Math.floor(unrankedIndex / 4));
      unrankedIndex++;
    }
  }
  function branch(parent: string): ElkNode[] {
    return (byParent.get(parent) ?? []).map((item) => {
      const partition: Record<string, string> = vertical && parent === page.parent ? {
        "elk.partitioning.partition": String(partitions.get(item.id) ?? unrankedPartitions.get(item.id) ?? ranked.length),
      } : {};
      if (groups.has(item.id)) {
        const layer = collapsed.has(item.id);
        const width = layer ? layerWidth : 258;
        const height = layer ? layerHeight : 62;
        const children = branch(item.id);
        // ELK reads a compound node's minimum size before it rotates the layout.
        const minimum = vertical && children.length ? `(${height},${width})` : `(${width},${height})`;
        const top = layer ? height : vertical ? 50 : 61;
        const bottom = vertical ? 12 : 16;
        return {
          id: item.id, width, height, children,
          layoutOptions: {
            ...(routed.length || vertical ? dense : packing),
            ...partition,
            "elk.nodeSize.constraints": "MINIMUM_SIZE",
            "elk.nodeSize.minimum": minimum,
            "elk.padding": `[top=${top},left=16,bottom=${bottom},right=16]`,
          },
        };
      }
      if (item.kind === "component" && !outside.has(item.id)) {
        return { id: item.id, width: 232, height: item.responsibilities?.length ? 112 : 76, layoutOptions: partition };
      }
      const detail = cardDetails(item).join(" · ");
      const wide = isOperation(item) || item.annotation !== undefined;
      if (item.module && !outside.has(item.id)) return { id: item.id, width: narrow ? 190 : 234,
        height: item.kind === "class" ? 138 : wide || detail ? 90 : 68, layoutOptions: partition };
      if (reading && item.kind === "module") return { id: item.id, width: narrow ? 150 : 226, height: 74, layoutOptions: partition };
      if (packed && !wide) return { id: item.id, width: 158, height: 58 };
      if (compact && !wide) return { id: item.id, width: outside.has(item.id) ? 128 : 158, height: 58, layoutOptions: partition };
      return { id: item.id, width: wide ? 388 : item.kind === "module" ? 196 : 180, height: wide ? 52 + 16 * Math.ceil(detail.length / 46) : 68,
        layoutOptions: partition };
    });
  }
  const interfaceGap = Math.max(compact ? 31 : 56, ...routed.filter(({ kind }) => kind === "interface")
    .map(({ relations }) => Math.min(290, 40 + (relations[0].title?.length ?? 18) * 7)));
  const graph: ElkNode = {
    id: page.parent,
    layoutOptions: vertical ? {
      ...orthogonal,
      "elk.direction": "DOWN",
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.partitioning.activate": "true",
      "elk.separateConnectedComponents": "false",
      "elk.layered.spacing.nodeNodeBetweenLayers": "10",
      "elk.layered.spacing.edgeNodeBetweenLayers": "4",
      ...dense,
    } : routed.length ? {
      ...orthogonal,
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.layered.spacing.nodeNodeBetweenLayers": String(interfaceGap),
      ...dense,
    } : packed ? { ...packing, "elk.spacing.nodeNode": String(packedGap), "elk.aspectRatio": "2.25" } : narrow ? { ...packing, "elk.aspectRatio": "0.6" } : packing,
    children: branch(page.parent),
    edges: routed.map(bundle => ({ id: bundleId(bundle), sources: [bundle.source.id], targets: [bundle.target.id] })),
  };
  return { graph, vertical };
}

export function packedRoute(source: PlacedNode, target: PlacedNode, index: number): Route {
  const start = { x: source.position.x + source.width, y: source.position.y + source.height / 2 };
  const end = { x: target.position.x, y: target.position.y + target.height / 2 };
  const lane = packedGap / 2 + (index % 3 - 1) * 3;
  const exit = start.x + lane;
  const entry = end.x - lane;
  // The gutter above each row keeps long lines clear of the cards.
  const row = source.position.y - lane;
  return [[start, { x: exit, y: start.y }, { x: exit, y: row }, { x: entry, y: row },
    { x: entry, y: end.y }, end]];
}
