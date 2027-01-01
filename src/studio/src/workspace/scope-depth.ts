import { useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import { isParentLoaded } from "./architecture-tree.js";
import type { ArchitectureTree, ScopeDepth } from "./contracts.js";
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

export function useScopeDepth(initial: ScopeDepth | undefined, projectKey: string) {
  const [depth, setDepthState] = useState<ScopeDepth>(() => resolveScopeDepth(initial));
  function setDepth(next: ScopeDepth) {
    setDepthState(next);
    savePersistedContext(projectKey, { depth: next });
  }
  return { depth, setDepth };
}
