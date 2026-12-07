import type { UmlView } from "../design-model/contracts.js";
import type { ArtifactKind, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree } from "./architecture-tree.js";
import type { StudioMode } from "./contracts.js";
import { system } from "./workspace-state.js";

export const modes: readonly { id: StudioMode; label: string }[] = [
  { id: "explore", label: "Explore" },
  { id: "design", label: "Design" },
];

export function modeFor(artifact: ArtifactKind): StudioMode {
  return artifact === "target" ? "design" : "explore";
}

export function modeRefusal(mode: StudioMode, artifact: ArtifactKind): string | null {
  if (mode === modeFor(artifact)) return null;
  return mode === "explore"
    ? "No measured scan is loaded. Start Studio on a project to measure it."
    : "Design edits a Target contract tree. Start Studio with --target.";
}

export const views: readonly { id: UmlView; label: string; refusal: string }[] = [
  { id: "system", label: "System", refusal: "The system root is not available." },
  { id: "components", label: "Components", refusal: "This Target has no component with children." },
  { id: "internal", label: "Internal", refusal: "Select a component with children." },
  { id: "interface", label: "Interface", refusal: "Select a component that declares public names." },
];

export function viewOwner(
  view: UmlView, tree: ArchitectureTree, current: StudioItem, selection: StudioItem | null,
): StudioItem | null {
  // The system item holds the root, but it is no component to open.
  const hasChildren = (item: StudioItem) =>
    item.id !== tree.root.id && item.id !== system.id && !!tree.children.get(item.id)?.length;
  switch (view) {
    case "system":
      return tree.root;
    case "components":
      return [selection, current].find(item => item && hasChildren(item)) ??
        [...tree.items.values()].find(hasChildren) ?? null;
    case "internal":
      return [selection, current].find(item => item && hasChildren(item)) ?? null;
    case "interface":
      return [selection ?? current].find(item => item.public?.length) ?? null;
  }
}
