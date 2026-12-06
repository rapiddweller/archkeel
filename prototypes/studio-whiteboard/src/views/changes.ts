import type { ContractFiles, ContractNode } from '../contract/model';

// The difference between the loaded revision and the draft: what an owner reviews
// before authorization. It compares declarations only; it is not a verification.

export type Change = 'added' | 'changed' | 'removed';

export interface ChangeLine {
  change: Change;
  what: string;
  cardId: string;
}

const byId = (files: ContractFiles) => new Map(Object.values(files.nodes).map((d) => [d.id, d]));
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

function keyed<T>(doc: ContractNode | undefined, list: (d: ContractNode) => T[] | undefined, key: (x: T) => string): Map<string, T> {
  return new Map((doc ? (list(doc) ?? []) : []).map((x) => [key(x), x]));
}

function compare<T>(out: ChangeLine[], before: Map<string, T>, after: Map<string, T>, label: string, cardId: (k: string) => string) {
  for (const [k, v] of after) {
    const old = before.get(k);
    if (old === undefined) out.push({ change: 'added', what: `${label}${k}`, cardId: cardId(k) });
    else if (!same(old, v)) out.push({ change: 'changed', what: `${label}${k}`, cardId: cardId(k) });
  }
  for (const k of before.keys()) if (!after.has(k)) out.push({ change: 'removed', what: `${label}${k}`, cardId: cardId(k) });
}

export function changes(baseline: ContractFiles, draft: ContractFiles): ChangeLine[] {
  const out: ChangeLine[] = [];
  const a = byId(baseline);
  const b = byId(draft);
  for (const id of new Set([...a.keys(), ...b.keys()])) {
    const before = a.get(id);
    const after = b.get(id);
    if (!before && after) {
      out.push({ change: 'added', what: `component ${id}`, cardId: id });
      continue;
    }
    if (before && !after) {
      out.push({ change: 'removed', what: `component ${id}`, cardId: id });
      continue;
    }
    if (same(before, after)) continue;
    const { provides: _p1, types: _t1, ...restBefore } = before!;
    const { provides: _p2, types: _t2, ...restAfter } = after!;
    if (!same(restBefore, restAfter)) out.push({ change: 'changed', what: `component ${id}`, cardId: id });
    compare(out, keyed(before, (d) => d.provides, (i) => i.id), keyed(after, (d) => d.provides, (i) => i.id), `interface ${id}/`, (k) => `if:${id}/${k}`);
    compare(out, keyed(before, (d) => d.types, (t) => t.name), keyed(after, (d) => d.types, (t) => t.name), `type ${id}.`, (k) => `dt:${id}.${k}`);
  }
  return out;
}
