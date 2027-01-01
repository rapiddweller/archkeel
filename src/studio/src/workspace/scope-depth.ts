import { useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import { isParentLoaded, treeMatchesSnapshot } from "./architecture-tree.js";
import type { ArchitectureTree, DescendantsState, ScopeDepth, StudioMode } from "./contracts.js";
import { savePersistedContext } from "./context-persistence.js";

export function supportsScopeDepth(kind: string | undefined): boolean {
  return kind === "system" || kind === "part" || kind === "component";
}

export function resolveScopeDepth(saved?: ScopeDepth): ScopeDepth {
  return saved === "descendants" ? "descendants" : "direct";
}

export function scopeDepthLabel(depth: ScopeDepth): string {
  return depth === "descendants" ? "All descendants" : "Direct";
}

// Collect every descendant component under `ownerId` exactly once, guarding against parent cycles.
export function collectDescendantComponents(
  tree: ArchitectureTree,
  ownerId: string,
): StudioItem[] {
  const result: StudioItem[] = [];
  const seen = new Set<string>([ownerId]);
  const queue = [...(tree.children.get(ownerId) ?? [])];
  for (let i = 0; i < queue.length; i += 1) {
    const item = queue[i];
    if (seen.has(item.id)) continue;
    seen.add(item.id);
    if (item.kind === "component") {
      result.push(item);
    }
    const nested = tree.children.get(item.id);
    if (nested) {
      queue.push(...nested);
    }
  }
  return result;
}

// Return true when every reachable component under `ownerId` has its children loaded in `tree`.
export function isSubtreeLoaded(tree: ArchitectureTree, ownerId: string): boolean {
  if (tree.loadedParents === undefined) return true;
  const seen = new Set<string>();
  const queue = [ownerId];
  for (let i = 0; i < queue.length; i += 1) {
    const id = queue[i];
    if (seen.has(id)) continue;
    seen.add(id);
    if (!isParentLoaded(tree, id)) return false;
    for (const child of tree.children.get(id) ?? []) {
      if (child.kind === "component" || child.kind === "part") {
        queue.push(child.id);
      }
    }
  }
  return true;
}

export function scopeMembersForDepth(
  tree: ArchitectureTree,
  ownerId: string,
  depth: ScopeDepth,
): StudioItem[] {
  if (depth === "descendants") {
    return collectDescendantComponents(tree, ownerId);
  }
  return (tree.children.get(ownerId) ?? []).filter(item => item.kind === "component");
}

export interface DescendantsResolutionInput {
  readonly depth: ScopeDepth;
  readonly mode: StudioMode;
  readonly files: boolean;
  readonly ownerId: string;
  readonly ownerKind: string | undefined;
  readonly responseSnapshot: string | null | undefined;
  readonly tree: ArchitectureTree | null;
  readonly treeCurrent: boolean;
  readonly treeFailed: boolean;
  readonly treeError: string | null;
  readonly retryTree: () => void;
}

// Publish descendants only when the tree matches the active map snapshot and contains the owner.
export function resolveDescendantsState(input: DescendantsResolutionInput): DescendantsState | undefined {
  const {
    depth, mode, files, ownerId, ownerKind, responseSnapshot, tree, treeCurrent, treeFailed, treeError, retryTree,
  } = input;
  if (depth !== "descendants" || mode !== "explore" || files || !supportsScopeDepth(ownerKind)) return undefined;
  if (!responseSnapshot) {
    return treeError ? { status: "error", error: treeError, retry: retryTree } : { status: "loading" };
  }
  if (!tree || !treeMatchesSnapshot(tree, responseSnapshot)) {
    if (treeError) return { status: "error", error: treeError, retry: retryTree };
    if (treeCurrent || treeFailed) {
      return { status: "error", error: "The architecture tree and map describe different snapshots.", retry: retryTree };
    }
    return { status: "loading" };
  }
  if (!tree.items.has(ownerId)) {
    if (treeError) return { status: "error", error: treeError, retry: retryTree };
    if (tree.loadedParents === undefined) {
      return { status: "error", error: "The architecture tree does not include the current scope.", retry: retryTree };
    }
    return { status: "loading" };
  }
  if (isSubtreeLoaded(tree, ownerId)) {
    return { status: "ready", items: scopeMembersForDepth(tree, ownerId, "descendants") };
  }
  return treeError ? { status: "error", error: treeError, retry: retryTree } : { status: "loading" };
}

export function useScopeDepth(initial: ScopeDepth | undefined, projectKey: string) {
  const [depth, setDepthState] = useState<ScopeDepth>(() => resolveScopeDepth(initial));
  function setDepth(next: ScopeDepth) {
    setDepthState(next);
    savePersistedContext(projectKey, { depth: next });
  }
  return { depth, setDepth };
}
