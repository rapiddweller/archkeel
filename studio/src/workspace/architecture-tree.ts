import { fetchChildren } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import { system } from "./workspace-state.js";

export interface ArchitectureTree {
  root: StudioItem;
  items: ReadonlyMap<string, StudioItem>;
  children: ReadonlyMap<string, readonly StudioItem[]>;
  chain(id: string): StudioItem[];
}

export function publishedRoot(items: readonly StudioItem[]): StudioItem {
  const top = items.filter(item => item.parent === system.id);
  const item = top[0];
  return top.length === 1 && item.kind === "component" && item.path === "" ? item : system;
}

export function buildTree(base: StudioItem, pages: readonly (readonly StudioItem[])[]): ArchitectureTree {
  const rows = pages.flat();
  const items = new Map([[base.id, base]]);
  for (const item of rows) {
    if (items.has(item.id)) throw new Error("The architecture tree repeats a component.");
    items.set(item.id, item);
  }
  const root = publishedRoot(rows);
  const children = new Map<string, StudioItem[]>();
  const checked = new Set([base.id]);
  function chain(id: string, known: ReadonlySet<string> = new Set()): StudioItem[] {
    const result: StudioItem[] = [];
    const seen = new Set<string>();
    let item = items.get(id);
    while (item && !known.has(item.id)) {
      if (seen.has(item.id)) throw new Error("The architecture tree contains a parent cycle.");
      seen.add(item.id);
      if (item.id !== base.id || root.id === base.id) result.push(item);
      if (item.id === base.id) break;
      item = item.parent ? items.get(item.parent) : undefined;
      if (!item) throw new Error("The architecture tree does not publish a parent.");
    }
    return result.reverse();
  }
  for (const item of rows) {
    for (const ancestor of chain(item.id, checked)) checked.add(ancestor.id);
    if (!item.parent) continue;
    const siblings = children.get(item.parent) ?? [];
    siblings.push(item);
    children.set(item.parent, siblings);
  }
  return { root, items, children, chain };
}

function isComponent(item: StudioItem): boolean {
  return item.kind === "component" || item.kind === "part";
}

export async function loadArchitectureTree(active: () => boolean): Promise<ArchitectureTree | null> {
  const pages: StudioItem[][] = [];
  let parents = [system];
  const scheduled = new Set([system.id]);
  while (parents.length && active()) {
    const next: StudioItem[] = [];
    await forEachPublished(parents, active, async parent => {
      const cursors = new Set<string>();
      let cursor: string | undefined;
      do {
        const page = await fetchChildren(parent.id, 100, cursor);
        if (!active()) return;
        const components = page.items.filter(isComponent);
        pages.push(components);
        for (const item of components) {
          if (item.parent !== parent.id) throw new Error("The architecture tree publishes a different parent.");
          if (scheduled.has(item.id)) throw new Error("The architecture tree repeats a component.");
          scheduled.add(item.id);
          if (item.has_children !== false) next.push(item);
        }
        cursor = page.next_cursor ?? undefined;
        if (cursor && cursors.has(cursor)) throw new Error("The architecture tree repeats a cursor.");
        if (cursor) cursors.add(cursor);
      } while (cursor);
    });
    parents = next;
  }
  return active() ? buildTree(system, pages) : null;
}

export async function forEachPublished<T>(
  items: readonly T[], active: () => boolean, read: (item: T) => Promise<void>,
): Promise<void> {
  const queue = items.values();
  async function worker() {
    for (const item of queue) {
      if (!active()) return;
      await read(item);
    }
  }
  await Promise.all(Array.from({ length: Math.min(4, items.length) }, worker));
}
