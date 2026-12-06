import type { ContractFiles, ContractNode, DataType, Grant } from './model';

// Containment is derived from the directory tree, never stored (PROPOSAL section 2:
// `path` and `parent` are "never written"). The nearest ancestor directory with a
// `.archkeel.json` is the parent.

export interface TreeNode {
  id: string;
  dir: string;
  doc: ContractNode;
  parent: string | null;
  children: string[];
  depth: number;
}

export interface Tree {
  root: string;
  byId: Map<string, TreeNode>;
}

function parentDir(dir: string, dirs: Set<string>): string | null {
  let d = dir;
  while (d !== '') {
    const cut = d.lastIndexOf('/');
    d = cut < 0 ? '' : d.slice(0, cut);
    if (dirs.has(d)) return d;
  }
  return null;
}

export function buildTree(files: ContractFiles): Tree {
  const dirs = new Set(Object.keys(files.nodes));
  if (!dirs.has('')) throw new Error('The tree has no root .archkeel.json');
  const idOfDir = new Map<string, string>();
  for (const [dir, doc] of Object.entries(files.nodes)) idOfDir.set(dir, doc.id);
  const byId = new Map<string, TreeNode>();
  for (const dir of [...dirs].sort()) {
    const doc = files.nodes[dir]!;
    const pdir = dir === '' ? null : parentDir(dir, dirs);
    byId.set(doc.id, { id: doc.id, dir, doc, parent: pdir === null ? null : idOfDir.get(pdir)!, children: [], depth: 0 });
  }
  for (const node of byId.values()) {
    if (node.parent !== null) byId.get(node.parent)?.children.push(node.id);
  }
  const root = idOfDir.get('')!;
  const setDepth = (id: string, depth: number) => {
    const n = byId.get(id)!;
    n.depth = depth;
    n.children.sort();
    n.children.forEach((c) => setDepth(c, depth + 1));
  };
  setDepth(root, 0);
  return { root, byId };
}

export function ancestors(tree: Tree, id: string): string[] {
  const out: string[] = [];
  for (let p = tree.byId.get(id)?.parent ?? null; p !== null; p = tree.byId.get(p)?.parent ?? null) out.push(p);
  return out;
}

/** The node itself, or the ancestor of it that is in `visible`. */
export function liftTo(tree: Tree, id: string, visible: Set<string>): string | null {
  if (visible.has(id)) return id;
  return ancestors(tree, id).find((a) => visible.has(a)) ?? null;
}

export interface GrantEdge {
  consumer: string;
  provider: string;
  grant: Grant;
}

export function allGrants(tree: Tree): GrantEdge[] {
  const out: GrantEdge[] = [];
  for (const n of tree.byId.values()) {
    for (const g of n.doc.requires ?? []) out.push({ consumer: n.id, provider: g.component, grant: g });
  }
  return out;
}

/** Resolve `Name` (local to `owner`) or `component.Name`. */
export function resolveType(tree: Tree, owner: string, name: string): { owner: string; type: DataType } | null {
  const dot = name.indexOf('.');
  const comp = dot < 0 ? owner : name.slice(0, dot);
  const local = dot < 0 ? name : name.slice(dot + 1);
  const type = tree.byId.get(comp)?.doc.types?.find((t) => t.name === local);
  return type ? { owner: comp, type } : null;
}
