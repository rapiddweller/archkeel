import { useEffect, useRef, useState } from "react";
import { fetchChildren } from "../api/studio-api.js";
import { declaredLayer, type ContractDocumentSnapshot, type ContractNodeView } from "../design-model/contracts.js";
import type { JsonValue, MapResponse, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree } from "./contracts.js";
import { system } from "./workspace-state.js";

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

export function isParentLoaded(tree: ArchitectureTree, parentId: string): boolean {
  if (tree.loadedParents === undefined || tree.loadedParents.has(parentId)) return true;
  return tree.items.get(parentId)?.has_children === false;
}

/** Read every cursor page of direct component children for one parent, pinned to one snapshot. */
export async function readParentChildren(
  parentId: string,
  active: () => boolean,
  expectedSnapshot?: string,
): Promise<{ snapshot: string; items: StudioItem[] } | null> {
  let snapshot = expectedSnapshot;
  const items: StudioItem[] = [];
  const seen = new Set<string>();
  const cursors = new Set<string>();
  let cursor: string | undefined;
  do {
    if (!active()) return null;
    const page = await fetchChildren(parentId, 100, cursor, snapshot);
    if (!active()) return null;
    if (!page.snapshot || (snapshot && snapshot !== page.snapshot)) {
      throw new Error("The architecture tree pages do not describe the same snapshot.");
    }
    snapshot = page.snapshot;
    for (const item of page.items) {
      if (!isComponent(item)) continue;
      if (item.parent !== parentId) throw new Error("The architecture tree publishes a different parent.");
      if (seen.has(item.id)) throw new Error("The architecture tree repeats a component.");
      seen.add(item.id);
      items.push(item);
    }
    cursor = page.next_cursor ?? undefined;
    if (cursor && cursors.has(cursor)) throw new Error("The architecture tree repeats a cursor.");
    if (cursor) cursors.add(cursor);
  } while (cursor);
  if (!snapshot) throw new Error("The architecture tree pages do not describe the same snapshot.");
  return { snapshot, items };
}

/** Merge one parent's newly loaded component children into an existing lazy tree for the same snapshot. */
export function mergeTreeChildren(
  tree: ArchitectureTree,
  base: StudioItem,
  parentId: string,
  children: readonly StudioItem[],
  snapshot: string,
): ArchitectureTree {
  if (!snapshot || !tree.snapshot || tree.snapshot !== snapshot) {
    throw new Error("The architecture tree pages do not describe the same snapshot.");
  }
  if (!tree.items.has(parentId)) throw new Error("The architecture tree does not publish a parent.");
  if (isParentLoaded(tree, parentId)) return tree;
  for (const item of children) {
    if (item.parent !== parentId) throw new Error("The architecture tree publishes a different parent.");
    if (tree.items.has(item.id)) throw new Error("The architecture tree repeats a component.");
  }
  const existing = [...tree.items.values()].filter(item => item.id !== base.id);
  const next = buildTree(base, [existing, children]);
  const loadedParents = new Set(tree.loadedParents ?? []);
  loadedParents.add(parentId);
  return { ...next, snapshot: tree.snapshot, loadedParents };
}

function withBranchStatus(
  tree: ArchitectureTree,
  loadingParents: ReadonlySet<string>,
  failedParents: ReadonlyMap<string, string>,
): ArchitectureTree {
  return {
    ...tree,
    ...(tree.loadedParents ? { loadedParents: tree.loadedParents } : {}),
    ...(loadingParents.size ? { loadingParents: new Set(loadingParents) } : {}),
    ...(failedParents.size ? { failedParents: new Map(failedParents) } : {}),
  };
}

export async function loadArchitectureTree(
  active: () => boolean,
  systemName?: string | null,
  discovery?: MapResponse,
  eager = true,
): Promise<ArchitectureTree | null> {
  const base = systemName ? { ...system, name: systemName, display_name: systemName } : system;
  // A module-only system has no component children to page through.
  if (discovery?.parent === system.id && discovery.scope_complete && !discovery.scope_truncated &&
      discovery.module_total !== null && !discovery.items.some(isComponent) && !discovery.groups.some(isComponent)) {
    return { ...buildTree(base, []), snapshot: discovery.snapshot, loadedParents: new Set([base.id]) };
  }
  const pages: StudioItem[][] = [];
  let snapshot: string | undefined;
  const loadedParents = new Set<string>();
  if (!eager) {
    const top = await readParentChildren(base.id, active, snapshot);
    if (!top || !active()) return null;
    snapshot = top.snapshot;
    loadedParents.add(base.id);
    pages.push(top.items);
    // Load the single published root's direct children so startup shows top-level components without BFS.
    const root = publishedRoot(top.items, base);
    if (root.id !== base.id && root.has_children !== false) {
      const rootChildren = await readParentChildren(root.id, active, snapshot);
      if (!rootChildren || !active()) return null;
      pages.push(rootChildren.items);
      loadedParents.add(root.id);
    }
    return { ...buildTree(base, pages), snapshot, loadedParents };
  }
  let parents = [base];
  const scheduled = new Set([base.id]);
  while (parents.length && active()) {
    const next: StudioItem[] = [];
    await forEachPublished(parents, active, async parent => {
      const result = await readParentChildren(parent.id, active, snapshot);
      if (!result || !active()) return;
      if (snapshot && snapshot !== result.snapshot) {
        throw new Error("The architecture tree pages do not describe the same snapshot.");
      }
      snapshot = result.snapshot;
      pages.push(result.items);
      for (const item of result.items) {
        if (scheduled.has(item.id)) throw new Error("The architecture tree repeats a component.");
        scheduled.add(item.id);
        if (item.has_children !== false) next.push(item);
      }
    });
    parents = next;
  }
  return active() ? { ...buildTree(base, pages), snapshot } : null;
}

export interface LazyTreeSnapshot {
  readonly tree: ArchitectureTree | null;
  readonly treeError: string | null;
  readonly loadedKey: string | null;
  readonly failedKey: string | null;
  readonly loadingRoot: boolean;
}

export interface LazyTreeController {
  getState(): LazyTreeSnapshot;
  loadRoot(key: string, systemName: string | null, discovery: MapResponse | undefined, eager: boolean): Promise<ArchitectureTree | null>;
  ensureChildren(parentId: string): Promise<void>;
  ensurePath(ids: readonly string[]): Promise<void>;
  invalidate(): void;
  dispose(): void;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "The architecture tree request failed.";
}

/** Snapshot-scoped lazy tree state with in-flight deduplication and stale-response cancellation. */
export function createLazyTreeController(onChange: (state: LazyTreeSnapshot) => void): LazyTreeController {
  let epoch = 0;
  let base: StudioItem = system;
  let rawTree: ArchitectureTree | null = null;
  let treeError: string | null = null;
  let loadedKey: string | null = null;
  let failedKey: string | null = null;
  let loadingRoot = false;
  let lastPath: readonly string[] = [];
  let resumingEpoch: number | null = null;
  let pendingResume = false;
  const inflight = new Map<string, Promise<void>>();
  const failedParents = new Map<string, string>();

  function state(): LazyTreeSnapshot {
    return {
      tree: rawTree ? withBranchStatus(rawTree, new Set(inflight.keys()), failedParents) : null,
      treeError,
      loadedKey,
      failedKey,
      loadingRoot,
    };
  }

  function emit() {
    onChange(state());
  }

  async function ensureChildren(parentId: string): Promise<void> {
    if (loadingRoot || !rawTree || !rawTree.snapshot) return;
    if (isParentLoaded(rawTree, parentId)) return;
    if (!rawTree.items.has(parentId)) return;
    const pending = inflight.get(parentId);
    if (pending) return pending;
    const myEpoch = epoch;
    const expectedSnapshot = rawTree.snapshot;
    failedParents.delete(parentId);
    const task = (async () => {
      let merged = false;
      try {
        const result = await readParentChildren(parentId, () => myEpoch === epoch, expectedSnapshot);
        if (!result || myEpoch !== epoch || !rawTree || rawTree.snapshot !== expectedSnapshot) return;
        rawTree = mergeTreeChildren(rawTree, base, parentId, result.items, result.snapshot);
        failedParents.delete(parentId);
        merged = true;
      } catch (error) {
        if (myEpoch !== epoch || !rawTree || rawTree.snapshot !== expectedSnapshot) return;
        failedParents.set(parentId, errorMessage(error));
      } finally {
        if (myEpoch === epoch) { inflight.delete(parentId); emit(); }
      }
      if (merged && myEpoch === epoch && lastPath.includes(parentId)) {
        if (resumingEpoch === myEpoch) { pendingResume = true; return; }
        resumingEpoch = myEpoch;
        try {
          do { pendingResume = false; await ensurePath(lastPath); } while (pendingResume && myEpoch === epoch);
        } finally { if (resumingEpoch === myEpoch) resumingEpoch = null; }
      }
    })();
    inflight.set(parentId, task);
    emit();
    return task;
  }

  async function ensurePath(ids: readonly string[]) {
    lastPath = ids;
    const myEpoch = epoch;
    for (const id of ids) {
      if (myEpoch !== epoch || loadingRoot || !rawTree) return;
      const item = rawTree.items.get(id);
      if (!item || !isComponent(item) || item.has_children === false) continue;
      if (!isParentLoaded(rawTree, id) && !failedParents.has(id)) await ensureChildren(id);
    }
  }

  return {
    getState: state,
    async loadRoot(key, systemName, discovery, eager) {
      const myEpoch = ++epoch;
      base = systemName ? { ...system, name: systemName, display_name: systemName } : system;
      loadingRoot = true;
      treeError = null;
      lastPath = [];
      resumingEpoch = null;
      pendingResume = false;
      inflight.clear();
      failedParents.clear();
      emit();
      try {
        const result = await loadArchitectureTree(() => myEpoch === epoch, systemName, discovery, eager);
        if (myEpoch !== epoch || !result) return null;
        rawTree = result;
        loadedKey = key;
        failedKey = null;
        treeError = null;
        loadingRoot = false;
        emit();
        return result;
      } catch (error) {
        if (myEpoch !== epoch) return null;
        failedKey = key;
        treeError = errorMessage(error);
        loadingRoot = false;
        emit();
        return null;
      }
    },
    ensureChildren,
    ensurePath,
    invalidate() { loadedKey = null; treeError = null; },
    dispose() { epoch += 1; lastPath = []; resumingEpoch = null; pendingResume = false; inflight.clear(); },
  };
}

export function useArchitectureTree(
  active: boolean,
  version: number,
  systemName: string | null,
  discovery?: MapResponse | null,
  options?: { eager?: boolean; scope?: readonly StudioItem[]; exploreOwner?: string },
) {
  const eager = options?.eager ?? false;
  const [request, setRequest] = useState(0);
  const controllerRef = useRef<LazyTreeController | null>(null);
  const [snapshot, setSnapshot] = useState<LazyTreeSnapshot>({
    tree: null, treeError: null, loadedKey: null, failedKey: null, loadingRoot: false,
  });
  if (!controllerRef.current) {
    controllerRef.current = createLazyTreeController(setSnapshot);
  }
  const basePrefix = `${version}:${request}:${systemName ?? ""}:`;
  const hasCompleteTree = !!snapshot.tree && snapshot.tree.loadedParents === undefined &&
    snapshot.loadedKey?.startsWith(basePrefix) === true;
  const key = `${basePrefix}${eager ? "eager" : "lazy"}`;
  const ensureKey = [
    ...(options?.scope?.map(item => item.id) ?? []),
    ...(options?.exploreOwner ? [options.exploreOwner] : []),
  ].join("\0");

  useEffect(() => {
    const controller = controllerRef.current!;
    if (!active || discovery === null) return;
    if (controller.getState().loadedKey === key || (hasCompleteTree && !eager)) return;
    void controller.loadRoot(key, systemName, discovery, eager);
  }, [active, key, systemName, discovery, eager, hasCompleteTree]);

  useEffect(() => {
    if (!active || !snapshot.tree || snapshot.loadingRoot || !ensureKey) return;
    void controllerRef.current!.ensurePath(ensureKey.split("\0"));
  }, [active, snapshot.tree?.snapshot, snapshot.loadingRoot, ensureKey]);

  useEffect(() => () => { controllerRef.current?.dispose(); }, []);

  const loadTreeChildren = useRef((parentId: string) => {
    void controllerRef.current?.ensureChildren(parentId);
  }).current;

  const treeCurrent = snapshot.loadedKey === key || (hasCompleteTree && !eager);
  return {
    tree: snapshot.tree,
    treeError: snapshot.treeError,
    treeCurrent,
    treeFailed: snapshot.failedKey === key,
    loadTreeChildren,
    retryTree() {
      controllerRef.current?.invalidate();
      setRequest(value => value + 1);
    },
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
