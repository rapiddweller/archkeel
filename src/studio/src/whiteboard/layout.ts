import type { ElkNode } from "elkjs";
import type { EdgeBundle, NeighborFocus } from "../workspace/contracts.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import { cardDetails, isOperation } from "./card-details.js";
import { bundleId } from "./relations.js";
import { languageName, publishedLanguages } from "./LanguageMarks.js";

type MapPage = Pick<MapResponse, "parent" | "groups" | "items" | "stubs">;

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

export const denseRelationLimit = 32;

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

// These frames belong only to the layout. They have no model identity or navigation target.
export function discoveryLayout(page: MapPage, lines: readonly EdgeBundle[], narrow: boolean) {
  const parts = new Map<string, { items: StudioItem[]; links: EdgeBundle[] }>();
  const loaded = new Set<string>();
  for (const item of page.items) {
    const key = item.part ?? "";
    const part = parts.get(key) ?? { items: [], links: [] };
    part.items.push(item);
    parts.set(key, part);
    loaded.add(item.id);
  }
  for (const line of lines) {
    const { source, target } = line;
    if (source.part === target.part && loaded.has(source.id) && loaded.has(target.id)) {
      parts.get(source.part ?? "")?.links.push(line);
    }
  }
  const frames = new Map<string, { title: string; counts: string }>();
  const shown: EdgeBundle[] = [];
  const children = [...parts].sort(([a], [b]) => a.localeCompare(b)).map(([part, { items, links }]) => {
    const id = JSON.stringify(["part-frame", part]);
    const pairs = links.filter(line => line.source.id !== line.target.id);
    const hub = connectionAnchors(pairs, [])[0]?.item;
    const incoming = pairs.filter(line => line.target.id === hub?.id);
    const outgoing = pairs.filter(line => line.source.id === hub?.id);
    // Keep one direction so the sample fits in two columns at readable zoom.
    const sample = pairs.length ? (incoming.length > outgoing.length ? incoming : outgoing).slice(0, narrow ? 1 : 2) : links.slice(0, 1);
    const ids = new Set(sample.flatMap(line => [line.source.id, line.target.id]));
    const cards = sample.length ? items.filter(item => ids.has(item.id)) : items.slice(0, narrow ? 1 : 2);
    shown.push(...sample);
    const languages = new Set(items.flatMap(publishedLanguages).map(languageName));
    if (items.some(item => item.language_unknown || (!item.language && !item.languages?.length))) languages.add("Language unknown");
    frames.set(id, {
      title: `${part ? `Part · ${part}` : "Part unpublished"} · ${[...languages].join(", ")}`,
      counts: `${cards.length} of ${items.length} loaded modules` +
        (lines.length ? ` · ${sample.length} of ${links.length} local lines` : ""),
    });
    const { graph } = buildLayoutGraph({ parent: id, items: cards, groups: [], stubs: [] }, sample, new Set(), narrow);
    graph.layoutOptions = { ...graph.layoutOptions, "elk.direction": narrow ? "DOWN" : "RIGHT",
      "elk.padding": "[top=66,left=16,bottom=16,right=16]",
      "elk.spacing.nodeNode": "18", "elk.layered.spacing.nodeNodeBetweenLayers": "72" };
    return graph;
  });
  const graph: ElkNode = { id: page.parent, children,
    layoutOptions: { "elk.algorithm": "box", "elk.aspectRatio": narrow ? "0.1" : "2.2" } };
  return { graph, frames, lines: shown, vertical: narrow };
}

export function buildLayoutGraph(page: MapPage, relations: readonly EdgeBundle[],
  collapsed: ReadonlySet<string> = new Set(), narrow = false): { graph: ElkNode; vertical: boolean } {
  const groups = new Set(page.groups.map((group) => group.id));
  const byParent = new Map<string, StudioItem[]>();
  const entries = pageItems(page);
  const outside = new Set(page.stubs.map(item => item.id));
  const compact = collapsed.size > 0 || outside.size > 1;
  const dense = relations.length > denseRelationLimit ? denseSpacing : {};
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
  // With no links, ELK puts siblings on one rank. A small system reads across,
  // larger scopes read down. No synthetic edges imply a dependency.
  const unlinked = {
    ...orthogonal,
    "elk.direction": !narrow && rootItems.length <= 4 && !groups.size ? "DOWN" : "RIGHT",
    "elk.separateConnectedComponents": "false",
    "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
    "elk.spacing.nodeNode": "40",
  };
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
        const bottom = vertical ? 12 : 26;
        return {
          id: item.id, width, height, children,
          layoutOptions: {
            ...(relations.length || vertical ? dense : unlinked),
            ...(item.kind === "directory" && relations.length ? {
              ...orthogonal, "elk.layered.spacing.nodeNodeBetweenLayers": narrow ? "54" : "92",
            } : {}),
            ...partition,
            "elk.nodeSize.constraints": "MINIMUM_SIZE",
            "elk.nodeSize.minimum": minimum,
            "elk.padding": `[top=${top},left=26,bottom=${bottom},right=26]`,
          },
        };
      }
      if (item.kind === "component" && outside.has(item.id)) return { id: item.id, width: 210, height: 82, layoutOptions: partition };
      if (item.kind === "component") {
        const height = item.responsibilities?.length ? 154
          : item.is_planned || (item.public_names?.length ?? 0) > 1 ? 100 : 78;
        return { id: item.id, width: narrow ? 232 : 280,
          height: height + (item.declared_interfaces?.count ? 18 : 0), layoutOptions: partition };
      }
      const detail = cardDetails(item).join(" · ");
      const wide = isOperation(item) || item.annotation !== undefined;
      if (item.module && !outside.has(item.id)) return { id: item.id, width: narrow ? 190 : 234,
        height: item.kind === "class" ? 138 : wide || detail ? 90 : 68, layoutOptions: partition };
      if (item.kind === "module" || item.kind === "directory") {
        const measured = !outside.has(item.id) && (item.physical_lines || item.import_targets);
        return { id: item.id, width: narrow ? (measured ? 202 : 162) : 242,
          height: (groups.has(parent) ? 70 : 82) + (measured ? 20 : 0), layoutOptions: partition };
      }
      if (compact && !wide) return { id: item.id, width: outside.has(item.id) ? 128 : 158, height: 58, layoutOptions: partition };
      return { id: item.id, width: wide ? 388 : 180, height: wide ? 52 + 16 * Math.ceil(detail.length / 46) : 68,
        layoutOptions: partition };
    });
  }
  const interfaceGap = Math.max(page.items.some(item => item.kind === "module" || item.kind === "directory") ? 96 : compact ? 31 : 56, ...relations.filter(({ kind }) => kind === "interface")
    .map(({ relations }) => Math.min(290, 40 + (relations[0].title?.length ?? 18) * 7)));
  const graph: ElkNode = {
    id: entries.has(page.parent) ? JSON.stringify(["canvas", page.parent]) : page.parent,
    layoutOptions: vertical ? {
      ...orthogonal,
      "elk.direction": "DOWN",
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.partitioning.activate": "true",
      "elk.separateConnectedComponents": "false",
      "elk.layered.spacing.nodeNodeBetweenLayers": "18",
      "elk.layered.spacing.edgeNodeBetweenLayers": "4",
      ...dense,
    } : relations.length ? {
      ...orthogonal,
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.layered.spacing.nodeNodeBetweenLayers": String(interfaceGap),
      ...dense,
    } : unlinked,
    children: branch(page.parent),
    edges: relations.map(bundle => ({ id: bundleId(bundle), sources: [bundle.source.id], targets: [bundle.target.id] })),
  };
  return { graph, vertical };
}
