import { useEffect, useRef, useState } from "react";
import { fetchChildren } from "../api/studio-api.js";
import { declaredLayer, type ContractDocumentSnapshot, type ContractNodeView, type JsonValue } from "../design-model/contracts.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree } from "./contracts.js";
import { system } from "./workspace-state.js";

export type { ArchitectureTree };

type JsonObject = { readonly [key: string]: JsonValue };

function isJsonObject(value: JsonValue | undefined): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stringList(value: JsonValue | undefined): string[] {
  return Array.isArray(value) ? value.filter((entry): entry is string => typeof entry === "string") : [];
}

function directoryOf(filePath: string): string {
  if (filePath === ".archkeel.json") return "";
  return filePath.endsWith("/.archkeel.json") ? filePath.slice(0, -("/.archkeel.json".length)) : filePath;
}

function providedOperations(node: JsonObject): string[] {
  if (!Array.isArray(node.provides)) return [];
  const names: string[] = [];
  for (const iface of node.provides) {
    if (!isJsonObject(iface) || typeof iface.id !== "string" || !Array.isArray(iface.operations)) continue;
    for (const op of iface.operations) {
      if (isJsonObject(op) && typeof op.name === "string") names.push(`${iface.id}.${op.name}`);
    }
  }
  return names;
}

export function matchesEvaluatedContract(live: string | null, evaluated: string | null, issues: readonly unknown[]): boolean {
  return issues.length === 0 && live !== null && evaluated !== null && /^[a-f0-9]{64}$/.test(live) && live === evaluated;
}

export function validContractDocuments(snapshot: ContractDocumentSnapshot): boolean {
  const nodes = Object.values(snapshot.documents);
  const ids = new Set<string>();
  if (nodes.length === 0) return false;
  for (const node of nodes) {
    if (!isJsonObject(node) || typeof node.id !== "string" || !node.id.trim() || ids.has(node.id)) return false;
    ids.add(node.id);
  }
  return true;
}

export function contractsFromSnapshot(snapshot: ContractDocumentSnapshot): ReadonlyMap<string, ContractNodeView> {
  const result = new Map<string, ContractNodeView>();
  for (const [path, node] of Object.entries(snapshot.documents)) {
    if (!isJsonObject(node) || typeof node.id !== "string") continue;
    result.set(`component:${node.id}`, { path, node });
  }
  return result;
}

// Build an ArchitectureTree directly from the authoritative v6 ContractDocumentSnapshot on disk
// so Design mode inside Verification reflects live contract edits without a source scan.
export function treeFromContract(
  snapshot: ContractDocumentSnapshot,
  baseTree: ArchitectureTree | null,
): ArchitectureTree | null {
  const entries: { path: string; dir: string; id: string; node: JsonObject }[] = [];
  const byDir = new Map<string, string>();
  for (const [path, node] of Object.entries(snapshot.documents)) {
    if (!isJsonObject(node) || typeof node.id !== "string") continue;
    const dir = directoryOf(path);
    entries.push({ path, dir, id: node.id, node });
    byDir.set(dir, `component:${node.id}`);
  }
  if (entries.length === 0) return baseTree;
  const parentOf = (dir: string): string => {
    if (dir === "") return system.id;
    let current = dir;
    while (current.includes("/")) {
      current = current.slice(0, current.lastIndexOf("/"));
      const found = byDir.get(current);
      if (found) return found;
    }
    return byDir.get("") ?? system.id;
  };
  const hasChild = new Set<string>();
  const resolvedParents = new Map<string, string>();
  for (const entry of entries) {
    const parentId = parentOf(entry.dir);
    resolvedParents.set(entry.id, parentId);
    hasChild.add(parentId);
  }
  const items: StudioItem[] = entries
    .sort((left, right) => left.dir.localeCompare(right.dir) || left.id.localeCompare(right.id))
    .map(({ dir, id, node }) => {
      const elementId = `component:${id}`;
      const existing = baseTree?.items.get(elementId);
      const declaredName = typeof node.name === "string" && node.name.trim() ? node.name.trim() : id;
      const provided = providedOperations(node);
      const publicNames = existing?.public?.length ? existing.public : provided;
      return {
        ...existing,
        id: elementId,
        name: declaredName,
        display_name: declaredName,
        kind: "component",
        parent: resolvedParents.get(id) ?? system.id,
        path: dir,
        has_children: hasChild.has(elementId),
        responsibilities: stringList(node.responsibilities),
        forbidden_responsibilities: stringList(node.forbidden_responsibilities),
        layer: declaredLayer(node),
        is_planned: node.lifecycle === "planned",
        ...(publicNames.length ? { public: publicNames } : {}),
      };
    });
  return buildTree(system, [items]);
}

export function publishedRoot(items: readonly StudioItem[], fallback: StudioItem = system): StudioItem {
  const top = items.filter(item => item.parent === system.id);
  const item = top[0];
  return top.length === 1 && item.kind === "component" && item.path === "" ? item : fallback;
}

export function buildTree(base: StudioItem, pages: readonly (readonly StudioItem[])[]): ArchitectureTree {
  const rows = pages.flat();
  const items = new Map([[base.id, base]]);
  for (const item of rows) {
    if (items.has(item.id)) throw new Error("The architecture tree repeats a component.");
    items.set(item.id, item);
  }
  const root = publishedRoot(rows, base);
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

export function treeMatchesSnapshot(tree: ArchitectureTree | null, snapshot: string): boolean {
  return !!tree?.snapshot && tree.snapshot === snapshot;
}

export async function loadArchitectureTree(
  active: () => boolean,
  systemName?: string | null,
  discovery?: MapResponse,
): Promise<ArchitectureTree | null> {
  const base = systemName ? { ...system, name: systemName, display_name: systemName } : system;
  // A module-only system has no component children to page through.
  if (discovery?.parent === system.id && discovery.scope_complete && !discovery.scope_truncated &&
      discovery.module_total !== null && !discovery.items.some(isComponent) && !discovery.groups.some(isComponent)) {
    return { ...buildTree(base, []), snapshot: discovery.snapshot };
  }
  const pages: StudioItem[][] = [];
  let snapshot: string | undefined;
  let parents = [base];
  const scheduled = new Set([base.id]);
  while (parents.length && active()) {
    const next: StudioItem[] = [];
    await forEachPublished(parents, active, async parent => {
      const cursors = new Set<string>();
      let cursor: string | undefined;
      do {
        const page = await fetchChildren(parent.id, 100, cursor);
        if (!active()) return;
        if (!page.snapshot || (snapshot && snapshot !== page.snapshot)) {
          throw new Error("The architecture tree pages do not describe the same snapshot.");
        }
        snapshot = page.snapshot;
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
  return active() ? { ...buildTree(base, pages), snapshot } : null;
}

export function useArchitectureTree(active: boolean, version: number, systemName: string | null, discovery?: MapResponse | null) {
  const [tree, setTree] = useState<ArchitectureTree | null>(null);
  const [treeError, setTreeError] = useState<string | null>(null);
  const [request, setRequest] = useState(0);
  const loaded = useRef<string | null>(null);
  const failed = useRef<string | null>(null);
  const key = `${version}:${request}:${systemName ?? ""}`;
  useEffect(() => {
    if (!active || loaded.current === key || discovery === null) return;
    let current = true;
    setTreeError(null);
    void loadArchitectureTree(() => current, systemName, discovery).then(
      result => {
        if (result && current) { loaded.current = key; setTree(result); setTreeError(null); }
      },
      (error: unknown) => {
        if (current) { failed.current = key; setTreeError(error instanceof Error ? error.message : "The architecture tree request failed."); }
        current = false;
      },
    );
    return () => { current = false; };
  }, [active, key, systemName, discovery]);
  return {
    tree, treeError, treeCurrent: loaded.current === key, treeFailed: failed.current === key,
    retryTree() { loaded.current = null; setTreeError(null); setRequest(value => value + 1); },
  };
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
