import { declaredLayer, type ContractDocumentSnapshot, type ContractNodeView } from "../design-model/contracts.js";
import type { JsonValue, StudioItem } from "../model/studio-model.js";
import { buildTree } from "./architecture-tree.js";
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
