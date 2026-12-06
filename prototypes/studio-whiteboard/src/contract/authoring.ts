import type { ContractFiles, ContractNode, DataType, Grant, Interface, LayoutFile, Operation } from './model';
import { buildTree } from './tree';
import { validate, type Problem } from './validate';

// The one writer of the prototype. The Inspector and the simulated agent both call
// `apply`, so both produce the same contract (5.0 goal, AC-02). An edit names the
// revision it was made on; a stale revision or an edit that adds a problem is refused
// and the last confirmed state stays (AC-03). Layout is outside the contract revision.

export type Author = 'architect' | 'agent';

export interface Draft {
  files: ContractFiles;
  revision: number;
}

export type Edit =
  | { kind: 'setResponsibilities'; id: string; responsibilities: string[]; forbidden: string[] }
  | { kind: 'setLayer'; id: string; layer: string }
  | { kind: 'setLifecycle'; id: string; planned: boolean }
  | { kind: 'addComponent'; parent: string; id: string; responsibility: string; planned: boolean }
  | { kind: 'removeComponent'; id: string }
  | { kind: 'putInterface'; id: string; oldId: string | null; iface: Interface }
  | { kind: 'removeInterface'; id: string; iface: string }
  | { kind: 'putOperation'; id: string; iface: string; oldName: string | null; op: Operation }
  | { kind: 'removeOperation'; id: string; iface: string; name: string }
  | { kind: 'putType'; id: string; oldName: string | null; type: DataType }
  | { kind: 'removeType'; id: string; name: string }
  | { kind: 'putGrant'; id: string; grant: Grant }
  | { kind: 'removeGrant'; id: string; provider: string };

export type Outcome = { ok: true; draft: Draft; problems: Problem[] } | { ok: false; reason: string };

function dirOf(files: ContractFiles, id: string): string {
  const dir = Object.keys(files.nodes).find((d) => files.nodes[d]!.id === id);
  if (dir === undefined) throw new Error(`No component "${id}"`);
  return dir;
}

function put<T>(list: T[] | undefined, match: (x: T) => boolean, value: T): T[] {
  const out = [...(list ?? [])];
  const at = out.findIndex(match);
  if (at < 0) out.push(value);
  else out[at] = value;
  return out;
}

/** Drop an empty optional list: the schema refuses `provides: []` where minItems applies. */
function tidy(doc: ContractNode): ContractNode {
  const out: ContractNode = { ...doc };
  for (const key of ['provides', 'types', 'requires', 'forbidden_responsibilities'] as const) {
    const v = out[key];
    if (Array.isArray(v) && v.length === 0) delete out[key];
  }
  return out;
}

function change(files: ContractFiles, edit: Edit, author: Author): ContractFiles {
  const nodes = { ...files.nodes };
  const layouts = { ...files.layouts };
  const update = (id: string, f: (d: ContractNode) => ContractNode) => {
    const dir = dirOf(files, id);
    nodes[dir] = tidy(f(structuredClone(nodes[dir]!)));
  };
  switch (edit.kind) {
    case 'setResponsibilities':
      update(edit.id, (d) => ({ ...d, responsibilities: edit.responsibilities, forbidden_responsibilities: edit.forbidden }));
      break;
    case 'setLayer':
      update(edit.id, (d) => {
        if (edit.layer.trim() === '') delete d.layer;
        else d.layer = edit.layer.trim();
        return d;
      });
      break;
    case 'setLifecycle':
      update(edit.id, (d) => {
        if (edit.planned) d.lifecycle = 'planned';
        else delete d.lifecycle;
        return d;
      });
      break;
    case 'addComponent': {
      const parent = dirOf(files, edit.parent);
      const dir = parent === '' ? edit.id : `${parent}/${edit.id}`;
      if (nodes[dir]) throw new Error(`${dir}/.archkeel.json exists`);
      nodes[dir] = {
        schema: 'archkeel-contract-6',
        id: edit.id,
        responsibilities: [edit.responsibility],
        ...(edit.planned ? { lifecycle: 'planned' as const } : {}),
        decided_by: author,
      };
      break;
    }
    case 'removeComponent': {
      const dir = dirOf(files, edit.id);
      if (dir === '') throw new Error('The root cannot be removed');
      const gone = new Set<string>();
      for (const d of Object.keys(nodes)) {
        if (d === dir || d.startsWith(`${dir}/`)) {
          gone.add(nodes[d]!.id);
          delete nodes[d];
          delete layouts[d];
        }
      }
      for (const d of Object.keys(nodes)) {
        const doc = nodes[d]!;
        if (doc.requires?.some((g) => gone.has(g.component))) {
          nodes[d] = tidy({ ...doc, requires: doc.requires.filter((g) => !gone.has(g.component)) });
        }
      }
      for (const [d, l] of Object.entries(layouts)) {
        layouts[d] = { ...l, positions: l.positions.filter((p) => !gone.has(p.id)) };
      }
      break;
    }
    case 'putInterface':
      update(edit.id, (d) => ({ ...d, provides: put(d.provides, (i) => i.id === (edit.oldId ?? edit.iface.id), edit.iface) }));
      break;
    case 'removeInterface':
      update(edit.id, (d) => ({ ...d, provides: (d.provides ?? []).filter((i) => i.id !== edit.iface) }));
      break;
    case 'putOperation':
      update(edit.id, (d) => ({
        ...d,
        provides: (d.provides ?? []).map((i) =>
          i.id !== edit.iface ? i : { ...i, operations: put(i.operations, (o) => o.name === (edit.oldName ?? edit.op.name), edit.op) }),
      }));
      break;
    case 'removeOperation':
      update(edit.id, (d) => ({
        ...d,
        provides: (d.provides ?? []).map((i) => (i.id !== edit.iface ? i : { ...i, operations: i.operations.filter((o) => o.name !== edit.name) })),
      }));
      break;
    case 'putType':
      update(edit.id, (d) => ({ ...d, types: put(d.types, (t) => t.name === (edit.oldName ?? edit.type.name), edit.type) }));
      break;
    case 'removeType':
      update(edit.id, (d) => ({ ...d, types: (d.types ?? []).filter((t) => t.name !== edit.name) }));
      break;
    case 'putGrant':
      update(edit.id, (d) => ({ ...d, requires: put(d.requires, (g) => g.component === edit.grant.component, { ...edit.grant, decided_by: author }) }));
      break;
    case 'removeGrant':
      update(edit.id, (d) => ({ ...d, requires: (d.requires ?? []).filter((g) => g.component !== edit.provider) }));
      break;
  }
  return { nodes, layouts };
}

export function apply(draft: Draft, edit: Edit, expectedRevision: number, author: Author): Outcome {
  if (expectedRevision !== draft.revision) {
    return { ok: false, reason: `Stale revision r${expectedRevision}: the draft is at r${draft.revision}. Nothing was written.` };
  }
  let files: ContractFiles;
  try {
    files = change(draft.files, edit, author);
    buildTree(files);
  } catch (e) {
    return { ok: false, reason: e instanceof Error ? e.message : String(e) };
  }
  const key = (p: Problem) => `${p.file}\u0000${p.message}`;
  const before = new Set(validate(draft.files).map(key));
  const problems = validate(files);
  const added = problems.filter((p) => !before.has(key(p)));
  if (added.length > 0) {
    return { ok: false, reason: `Refused, the edit adds ${added.length} problem(s): ${added.map((p) => `${p.file}: ${p.message}`).join('; ')}` };
  }
  return { ok: true, draft: { files, revision: draft.revision + 1 }, problems };
}

/** Positions only: no contract revision, because layout is outside the revision digest. */
export function placeCards(files: ContractFiles, scope: string, positions: LayoutFile['positions']): ContractFiles {
  const dir = dirOf(files, scope);
  const ids = new Set(positions.map((p) => p.id));
  const kept = (files.layouts[dir]?.positions ?? []).filter((p) => !ids.has(p.id));
  return { ...files, layouts: { ...files.layouts, [dir]: { schema: 'archkeel-layout-1', positions: [...kept, ...positions] } } };
}
