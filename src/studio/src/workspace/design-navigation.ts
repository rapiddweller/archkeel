import type { UmlView } from "../design-model/contracts.js";
import type { ArtifactKind, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree, StudioMode } from "./contracts.js";
import { system } from "./workspace-state.js";

interface ModeRow {
  id: StudioMode;
  label: string;
}

export const modes: readonly ModeRow[] = [
  { id: "explore", label: "Explore" },
  { id: "design", label: "Design" },
];

export function modeFor(artifact: ArtifactKind): StudioMode {
  return artifact === "target" ? "design" : "explore";
}

export function modeRefusal(mode: StudioMode, artifact: ArtifactKind): string | null {
  if (mode === modeFor(artifact)) return null;
  if (mode === "design" && artifact === "verification") return null;
  return mode === "explore"
    ? "No measured scan is loaded. Start Studio on a project to measure it."
    : "Design needs a verified contract. Explore shows why there is no verdict and what to do.";
}

interface ViewRow {
  id: UmlView;
  label: string;
  refusal: string;
}

export const views: readonly ViewRow[] = [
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
      return [selection, current].find(item => item && item.public?.length) ?? null;
  }
}

export function designOpenView(tree: ArchitectureTree, view: UmlView, item: StudioItem): UmlView | null {
  if (item.id === tree.root.id) return "system";
  if (tree.children.get(item.id)?.length) return view === "system" ? "components" : "internal";
  return item.public?.length ? "interface" : null;
}
