import type { ContractTree, NodeDocument, WriterReceipt } from "../model/contract-edit-model.js";

type Kind = "added" | "changed" | "removed" | "moved";
interface Difference {
  id: string;
  kind: Kind;
  from?: string;
  to?: string;
  fields: { name: string; before: unknown; after: unknown }[];
}

function indexOf(tree: ContractTree) {
  const entries = new Map<string, { path: string; node: NodeDocument }>();
  for (const [path, node] of Object.entries(tree.documents)) {
    if (entries.has(node.id)) return null;
    entries.set(node.id, { path, node });
  }
  return entries;
}

function fieldsOf(left?: NodeDocument, right?: NodeDocument) {
  const before = new Map(Object.entries(left ?? {}));
  const after = new Map(Object.entries(right ?? {}));
  return [...new Set([...before.keys(), ...after.keys()])].filter(name =>
    name !== "id" && name !== "schema" && JSON.stringify(before.get(name)) !== JSON.stringify(after.get(name))
  ).map(name => ({ name, before: before.get(name), after: after.get(name) }));
}

// Use the Contract id, never a similar path or a display name, to track a component.
export function compareDesign(base: ContractTree, disk: ContractTree, receipts: readonly WriterReceipt[] = []) {
  const items: Difference[] = [];
  const cards = new Map<string, Kind>();
  const links = new Map<string, Map<string, Kind>>();
  const left = indexOf(base), right = indexOf(disk);
  const matches = receipts.filter(row => row.before === base.revision && row.after === disk.revision);
  const receipt = matches.length === 1 ? matches[0] : undefined;
  const available = !!left && !!right && !base.issues.length && !disk.issues.length;
  if (available) {
    for (const id of new Set([...left.keys(), ...right.keys()])) {
      const old = left.get(id), next = right.get(id);
      const fields = fieldsOf(old?.node, next?.node);
      if (old?.path === next?.path && !fields.length) continue;
      const kind = !old ? "added" : !next ? "removed" : old.path !== next.path ? "moved" : "changed";
      items.push({ id, kind, from: old?.path, to: next?.path, fields });
      const source = `component:${id}`;
      cards.set(source, kind);
      if (!fields.some(field => field.name === "requires")) continue;
      const grants = (node?: NodeDocument) => new Map(node?.requires?.map(grant => [grant.component, grant]));
      const a = grants(old?.node), b = grants(next?.node);
      const targets = new Map<string, Kind>();
      for (const target of new Set([...a.keys(), ...b.keys()])) {
        if (JSON.stringify(a.get(target)) !== JSON.stringify(b.get(target))) {
          targets.set(`component:${target}`, !a.has(target) ? "added" : !b.has(target) ? "removed" : "changed");
        }
      }
      if (targets.size) links.set(source, targets);
    }
  }
  return { before: base.revision, after: disk.revision, available, receipt, items, cards, links };
}
