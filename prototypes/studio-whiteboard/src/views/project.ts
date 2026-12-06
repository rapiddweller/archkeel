import type { Interface, Operation } from '../contract/model';
import { BUILTIN_TYPES } from '../contract/model';
import { allGrants, ancestors, resolveType, type Tree } from '../contract/tree';
import { typeNames } from '../contract/typeexpr';

// The four UML views are projections of the contract tree. Nothing here is stored:
// a view is recomputed from the contract after each edit (no second semantic model).

export type ViewKind = 'system' | 'components' | 'internal' | 'interface';

export type Card =
  | { kind: 'component'; id: string; node: string; context: boolean; parent?: string }
  | { kind: 'frame'; id: string; node: string }
  | { kind: 'interface'; id: string; owner: string; iface: string; context: boolean }
  | { kind: 'datatype'; id: string; owner: string; name: string; context: boolean };

export type EdgeKind = 'dependency' | 'realization' | 'reference';

export interface DiagramEdge {
  id: string;
  source: string;
  target: string;
  kind: EdgeKind;
  label: string;
  required: boolean;
  planned: boolean;
}

export interface Diagram {
  view: ViewKind;
  scope: string;
  title: string;
  cards: Card[];
  edges: DiagramEdge[];
}

const ifaceId = (owner: string, iface: string) => `if:${owner}/${iface}`;
const typeId = (owner: string, name: string) => `dt:${owner}.${name}`;

/** The scope a view opens on: system = root, components = a container, others = the component. */
export function scopeFor(tree: Tree, view: ViewKind, selected: string): string {
  if (view === 'system') return tree.root;
  const node = tree.byId.get(selected) ?? tree.byId.get(tree.root)!;
  if (view === 'components') return node.children.length > 0 ? node.id : (node.parent ?? tree.root);
  return node.id === tree.root && node.children[0] ? node.children[0] : node.id;
}

/** The ancestor-or-self of `id` that is a child of an ancestor-or-self of `scope`. */
function contextOf(tree: Tree, id: string, scope: string): string {
  const scopeLine = new Set([scope, ...ancestors(tree, scope)]);
  let cur = id;
  for (const a of [id, ...ancestors(tree, id)]) {
    const parent = tree.byId.get(a)?.parent;
    cur = a;
    if (parent !== undefined && parent !== null && scopeLine.has(parent)) break;
  }
  return cur;
}

function insideOf(tree: Tree, id: string, scope: string): boolean {
  return id !== scope && ancestors(tree, id).includes(scope);
}

/** Lifted grant edges between visible cards; operation names aggregated in the label. */
function liftedGrants(tree: Tree, place: (id: string) => string | null): DiagramEdge[] {
  const byPair = new Map<string, DiagramEdge & { ops: Set<string> }>();
  for (const { consumer, provider, grant } of allGrants(tree)) {
    const s = place(consumer);
    const t = place(provider);
    if (s === null || t === null || s === t) continue;
    const key = `${s}->${t}`;
    const e = byPair.get(key) ?? { id: `g:${key}`, source: s, target: t, kind: 'dependency' as const, label: '', required: false, planned: true, ops: new Set<string>() };
    grant.through.forEach((r) => e.ops.add(r.slice(r.indexOf('.') + 1)));
    e.required ||= grant.obligation === 'required';
    e.planned &&= grant.lifecycle === 'planned';
    byPair.set(key, e);
  }
  return [...byPair.values()].map(({ ops, ...e }) => ({ ...e, label: ops.size > 0 ? [...ops].sort().join(', ') : 'types' }));
}

function boardOf(tree: Tree, view: 'system' | 'components', scope: string): Diagram {
  const s = tree.byId.get(scope)!;
  const visible = new Set(s.children);
  const context = new Set<string>();
  const place = (id: string): string | null => {
    if (visible.has(id)) return id;
    const lifted = [...visible].find((v) => insideOf(tree, id, v));
    if (lifted) return lifted;
    if (id === scope || view === 'system') return null;
    const c = contextOf(tree, id, scope);
    context.add(c);
    return c;
  };
  const edges = liftedGrants(tree, place).filter((e) => visible.has(e.source) || visible.has(e.target));
  const used = new Set(edges.flatMap((e) => [e.source, e.target]));
  const cards: Card[] = [
    ...s.children.map((id): Card => ({ kind: 'component', id, node: id, context: false })),
    ...[...context].filter((c) => used.has(c) && !visible.has(c)).map((id): Card => ({ kind: 'component', id, node: id, context: true })),
  ];
  const title = view === 'system' ? 'System · UML component diagram' : `${scope} · Component architecture`;
  return { view, scope, title, cards, edges };
}

function internalOf(tree: Tree, focus: string): Diagram {
  const f = tree.byId.get(focus)!;
  const frame = `frame:${focus}`;
  const inner = new Set(f.children);
  const context = new Set<string>();
  const place = (id: string): string | null => {
    if (inner.has(id)) return id;
    const lifted = [...inner].find((v) => insideOf(tree, id, v));
    if (lifted) return lifted;
    if (id === focus) return frame;
    const c = contextOf(tree, id, focus);
    context.add(c);
    return c;
  };
  const edges = liftedGrants(tree, place).filter((e) => !(context.has(e.source) && context.has(e.target)));
  const used = new Set(edges.flatMap((e) => [e.source, e.target]));
  const cards: Card[] = [
    { kind: 'frame', id: frame, node: focus },
    ...f.children.map((id): Card => ({ kind: 'component', id, node: id, context: false, parent: frame })),
    ...[...context].filter((c) => used.has(c)).map((id): Card => ({ kind: 'component', id, node: id, context: true })),
  ];
  return { view: 'internal', scope: focus, title: `${focus} · Internal architecture`, cards, edges };
}

function operationTypes(op: Operation): string[] {
  const sig = op.signature;
  return [...(sig?.parameters.flatMap((p) => typeNames(p.type)) ?? []), ...(sig ? typeNames(sig.returns) : []), ...(op.errors ?? []).flatMap(typeNames)];
}

function interfaceOf(tree: Tree, focus: string, typeDepth: number): Diagram {
  const f = tree.byId.get(focus)!;
  const cards = new Map<string, Card>();
  const edges: DiagramEdge[] = [];
  const builtins = new Set<string>(BUILTIN_TYPES);
  const addCard = (c: Card) => cards.has(c.id) || cards.set(c.id, c);
  addCard({ kind: 'component', id: focus, node: focus, context: false });

  const linkTypes = (from: string, owner: string, names: string[], depth: number) => {
    if (depth > typeDepth) return;
    for (const name of new Set(names)) {
      if (builtins.has(name)) continue;
      const hit = resolveType(tree, owner, name);
      if (!hit) continue;
      const id = typeId(hit.owner, hit.type.name);
      const fresh = !cards.has(id);
      addCard({ kind: 'datatype', id, owner: hit.owner, name: hit.type.name, context: hit.owner !== focus });
      if (!edges.some((e) => e.source === from && e.target === id)) {
        edges.push({ id: `r:${from}->${id}`, source: from, target: id, kind: 'reference', label: '', required: false, planned: hit.type.lifecycle === 'planned' });
      }
      if (fresh && hit.type.kind === 'record') linkTypes(id, hit.owner, hit.type.fields.flatMap((x) => typeNames(x.type)), depth + 1);
      if (fresh && hit.type.kind === 'enumeration') {
        linkTypes(id, hit.owner, hit.type.values.flatMap((v) => (typeof v === 'string' ? [] : v.fields.flatMap((x) => typeNames(x.type)))), depth + 1);
      }
    }
  };
  const showInterface = (owner: string, i: Interface, context: boolean) => {
    const id = ifaceId(owner, i.id);
    addCard({ kind: 'interface', id, owner, iface: i.id, context });
    return id;
  };

  for (const i of f.doc.provides ?? []) {
    const id = showInterface(focus, i, false);
    edges.push({ id: `z:${focus}->${id}`, source: focus, target: id, kind: 'realization', label: '', required: false, planned: false });
    linkTypes(id, focus, i.operations.flatMap(operationTypes), 1);
  }
  for (const { consumer, provider, grant } of allGrants(tree)) {
    if (provider !== focus && consumer !== focus) continue;
    const other = provider === focus ? consumer : provider;
    const p = tree.byId.get(provider);
    if (!p || !tree.byId.has(other)) continue;
    addCard({ kind: 'component', id: other, node: other, context: true });
    const byIface = new Map<string, string[]>();
    grant.through.forEach((r) => {
      const [iface, op] = r.split('.') as [string, string];
      byIface.set(iface, [...(byIface.get(iface) ?? []), op]);
    });
    const base = { kind: 'dependency' as const, required: grant.obligation === 'required', planned: grant.lifecycle === 'planned' };
    if (byIface.size === 0) edges.push({ ...base, id: `g:${consumer}->${provider}`, source: consumer, target: provider, label: 'types' });
    for (const [iface, ops] of byIface) {
      const decl = p.doc.provides?.find((i) => i.id === iface);
      const target = decl ? showInterface(provider, decl, provider !== focus) : provider;
      edges.push({ ...base, id: `g:${consumer}->${target}`, source: consumer, target, label: ops.join(', ') });
    }
  }
  return { view: 'interface', scope: focus, title: `${focus} · Interface architecture`, cards: [...cards.values()], edges };
}

export function project(tree: Tree, view: ViewKind, selected: string, typeDepth = 2): Diagram {
  const scope = scopeFor(tree, view, selected);
  if (view === 'system' || view === 'components') return boardOf(tree, view, scope);
  if (view === 'internal') return internalOf(tree, scope);
  return interfaceOf(tree, scope, typeDepth);
}
