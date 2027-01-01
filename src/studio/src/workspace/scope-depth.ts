import { useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree, ScopeDepth } from "./contracts.js";
import { savePersistedContext } from "./context-persistence.js";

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
