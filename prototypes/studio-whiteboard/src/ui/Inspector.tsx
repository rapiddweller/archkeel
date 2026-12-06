import { useEffect, useState } from 'react';
import type { DataType, Grant, Operation } from '../contract/model';
import { allGrants, type Tree } from '../contract/tree';
import { umlType } from '../contract/typeexpr';
import { operationLabel } from '../views/layout';
import { GrantEditor, OperationEditor, TypeEditor, type Run } from './editors';

// The Inspector shows one contract node: its stored intent, the facts derived from
// the tree (path, parent, consumers) and the states that are not available.

interface Props {
  tree: Tree;
  id: string;
  focus: string | null;
  run: Run;
  onSelect: (id: string) => void;
  onFocusType: (owner: string, name: string) => void;
}

type Open =
  | { what: 'op'; iface: string; op: Operation | null }
  | { what: 'iface' }
  | { what: 'type'; type: DataType | null }
  | { what: 'grant'; grant: Grant | null }
  | { what: 'child' }
  | null;

export function Inspector(p: Props) {
  const n = p.tree.byId.get(p.id);
  const [open, setOpen] = useState<Open>(null);
  const [duties, setDuties] = useState('');
  const [forbidden, setForbidden] = useState('');
  const [layer, setLayer] = useState('');
  const [failure, setFailure] = useState<string | null>(null);
  useEffect(() => {
    setDuties(n?.doc.responsibilities.join('\n') ?? '');
    setForbidden(n?.doc.forbidden_responsibilities?.join('\n') ?? '');
    setLayer(n?.doc.layer ?? '');
    setFailure(null);
  }, [n?.doc]);
  useEffect(() => setOpen(null), [p.id]);
  useEffect(() => {
    if (p.focus) document.getElementById(`focus-${p.focus}`)?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }, [p.focus]);
  if (!n) return <div className="inspector empty">Select a component.</div>;
  const doc = n.doc;
  const lines = (s: string) => s.split('\n').map((x) => x.trim()).filter(Boolean);
  const run: Run = (edit) => {
    const r = p.run(edit);
    setFailure(r);
    return r;
  };
  const consumers = allGrants(p.tree).filter((g) => g.provider === n.id);
  const done = () => setOpen(null);

  return (
    <div className="inspector">
      <div className="ins-head">
        <div className="stereo">UML component{doc.lifecycle === 'planned' ? ' · planned' : ''}</div>
        <h2>{n.id}</h2>
        <code className="path">{n.dir === '' ? '' : `${n.dir}/`}.archkeel.json</code>
        <div className="derived">parent: {n.parent ? <button className="link" onClick={() => p.onSelect(n.parent!)}>{n.parent}</button> : '— (root)'} · derived from the directory</div>
        <div className="states">
          <span className={`state ${doc.lifecycle === 'planned' ? 'planned' : 'declared'}`}>{doc.lifecycle === 'planned' ? 'planned' : 'declared'}</span>
          <span className="state na" title="No Discovery snapshot is loaded in this prototype">observed: no data</span>
          <span className="state na" title="No Eval result is loaded; the prototype never makes one up">verified: no data</span>
        </div>
      </div>
      {failure && <div className="refused">{failure}</div>}

      <section>
        <h4>Responsibilities</h4>
        <textarea rows={3} value={duties} onChange={(e) => setDuties(e.target.value)} />
        <h4>Forbidden responsibilities</h4>
        <textarea rows={2} value={forbidden} onChange={(e) => setForbidden(e.target.value)} />
        <div className="inline">
          <label>Layer <input value={layer} onChange={(e) => setLayer(e.target.value)} placeholder="—" /></label>
          <label><input type="checkbox" checked={doc.lifecycle === 'planned'} onChange={(e) => run({ kind: 'setLifecycle', id: n.id, planned: e.target.checked })} /> planned</label>
        </div>
        <button onClick={() => {
          const r = run({ kind: 'setResponsibilities', id: n.id, responsibilities: lines(duties), forbidden: lines(forbidden) });
          if (r === null && layer !== (doc.layer ?? '')) run({ kind: 'setLayer', id: n.id, layer });
        }}>Apply</button>
      </section>

      <section>
        <h4>Provided interfaces <span className="count">{doc.provides?.length ?? 0}</span></h4>
        {(doc.provides ?? []).map((i) => (
          <div key={i.id} id={`focus-if:${n.id}/${i.id}`} className={`block${p.focus === `if:${n.id}/${i.id}` ? ' focused' : ''}`}>
            <div className="block-head">«interface» <b>{i.id}</b>
              <button className="icon" title="Remove interface" onClick={() => run({ kind: 'removeInterface', id: n.id, iface: i.id })}>×</button>
            </div>
            {i.operations.map((op) => (
              open?.what === 'op' && open.iface === i.id && open.op?.name === op.name
                ? <OperationEditor key={op.name} owner={n.id} iface={i.id} op={op} run={run} done={done} />
                : (
                  <div key={op.name} className="member-row">
                    <code className={op.lifecycle === 'planned' ? 'planned' : ''}>{operationLabel(op)}</code>
                    {op.errors && <code className="raises">raises {op.errors.map(umlType).join(', ')}</code>}
                    <span className="row-actions">
                      <button className="link" onClick={() => setOpen({ what: 'op', iface: i.id, op })}>edit</button>
                      {i.operations.length > 1 && <button className="icon" onClick={() => run({ kind: 'removeOperation', id: n.id, iface: i.id, name: op.name })}>×</button>}
                    </span>
                  </div>
                )
            ))}
            {open?.what === 'op' && open.iface === i.id && open.op === null
              ? <OperationEditor owner={n.id} iface={i.id} op={null} run={run} done={done} />
              : <button className="link" onClick={() => setOpen({ what: 'op', iface: i.id, op: null })}>+ operation</button>}
          </div>
        ))}
        {open?.what === 'iface' ? <NewInterface owner={n.id} run={run} done={done} /> : <button onClick={() => setOpen({ what: 'iface' })}>+ Interface</button>}
      </section>

      <section>
        <h4>Data types <span className="count">{doc.types?.length ?? 0}</span></h4>
        {(doc.types ?? []).map((t) => (
          <div key={t.name} id={`focus-dt:${n.id}.${t.name}`} className={`block${p.focus === `dt:${n.id}.${t.name}` ? ' focused' : ''}`}>
            {open?.what === 'type' && open.type?.name === t.name
              ? <TypeEditor owner={n.id} type={t} run={run} done={done} />
              : (
                <>
                  <div className="block-head">«{t.kind === 'enumeration' ? 'enumeration' : t.kind === 'opaque' ? 'opaque' : 'dataType'}» <button className="link strong" onClick={() => p.onFocusType(n.id, t.name)}>{t.name}</button>
                    {t.lifecycle === 'planned' && <span className="state planned">planned</span>}
                    <span className="row-actions">
                      <button className="link" onClick={() => setOpen({ what: 'type', type: t })}>edit</button>
                      <button className="icon" onClick={() => run({ kind: 'removeType', id: n.id, name: t.name })}>×</button>
                    </span>
                  </div>
                  {t.kind === 'record' && t.fields.map((f) => <code key={f.name} className="field">{f.name}{f.omittable ? '?' : ''}: {umlType(f.type)}</code>)}
                  {t.kind === 'enumeration' && <code className="field">{t.values.map((v) => (typeof v === 'string' ? v : `${v.name}{${v.fields.map((f) => `${f.name}: ${umlType(f.type)}`).join(', ')}}`)).join(' | ')}</code>}
                  {t.methods && t.methods.map((m) => <code key={m.name} className="field">+ {operationLabel(m)}</code>)}
                </>
              )}
          </div>
        ))}
        {open?.what === 'type' && open.type === null ? <TypeEditor owner={n.id} type={null} run={run} done={done} /> : <button onClick={() => setOpen({ what: 'type', type: null })}>+ Data type</button>}
      </section>

      <section>
        <h4>Requires (grants) <span className="count">{doc.requires?.length ?? 0}</span></h4>
        {(doc.requires ?? []).map((g) => (
          open?.what === 'grant' && open.grant?.component === g.component
            ? <GrantEditor key={g.component} tree={p.tree} owner={n.id} grant={g} run={run} done={done} />
            : (
              <div key={g.component} className="block">
                <div className="block-head">→ <button className="link strong" onClick={() => p.onSelect(g.component)}>{g.component}</button>
                  {g.obligation === 'required' && <span className="pill">required</span>}
                  {g.lifecycle === 'planned' && <span className="state planned">planned</span>}
                  {g.decided_by && <span className="pill">{g.decided_by}</span>}
                  <span className="row-actions">
                    <button className="link" onClick={() => setOpen({ what: 'grant', grant: g })}>edit</button>
                    <button className="icon" onClick={() => run({ kind: 'removeGrant', id: n.id, provider: g.component })}>×</button>
                  </span>
                </div>
                <div className="muted">{g.rationale}</div>
                <code className="field">through: {g.through.length > 0 ? g.through.join(', ') : '[] (types only)'}</code>
                {g.uses?.map((u) => <code key={u.type} className="field">uses {u.type}: {u.members.join(', ')}</code>)}
              </div>
            )
        ))}
        {open?.what === 'grant' && open.grant === null ? <GrantEditor tree={p.tree} owner={n.id} grant={null} run={run} done={done} /> : <button onClick={() => setOpen({ what: 'grant', grant: null })}>+ Grant</button>}
      </section>

      <section>
        <h4>Consumers <span className="count">{consumers.length}</span> <span className="muted">derived from their grants</span></h4>
        {consumers.length === 0 && <div className="muted">No component declares a grant to {n.id}.</div>}
        {consumers.map((c) => (
          <div key={c.consumer} className="member-row">
            <button className="link" onClick={() => p.onSelect(c.consumer)}>↙ {c.consumer}</button>
            <code>{c.grant.through.join(', ') || 'types only'}</code>
          </div>
        ))}
      </section>

      <section>
        <h4>Contained components <span className="count">{n.children.length}</span></h4>
        {n.children.map((c) => <button key={c} className="chip" onClick={() => p.onSelect(c)}>{c}</button>)}
        {open?.what === 'child' ? <NewChild parent={n.id} dir={n.dir} run={run} done={done} /> : <button onClick={() => setOpen({ what: 'child' })}>+ Component in {n.id}</button>}
        {n.parent !== null && <button className="danger" onClick={() => run({ kind: 'removeComponent', id: n.id })}>Remove {n.id} and its subtree</button>}
      </section>
    </div>
  );
}

function NewInterface({ owner, run, done }: { owner: string; run: Run; done: () => void }) {
  const [id, setId] = useState('');
  const [op, setOp] = useState('');
  return (
    <div className="form">
      <label>Interface id (slug)<input value={id} onChange={(e) => setId(e.target.value)} className="mono" /></label>
      <label>First operation<input value={op} onChange={(e) => setOp(e.target.value)} className="mono" /></label>
      <div className="actions">
        <button className="primary" onClick={() => run({ kind: 'putInterface', id: owner, oldId: null, iface: { id: id.trim(), operations: [{ name: op.trim() }] } }) === null && done()}>Add interface</button>
        <button onClick={done}>Cancel</button>
      </div>
    </div>
  );
}

function NewChild({ parent, dir, run, done }: { parent: string; dir: string; run: Run; done: () => void }) {
  const [id, setId] = useState('');
  const [duty, setDuty] = useState('');
  const [planned, setPlanned] = useState(true);
  return (
    <div className="form">
      <label>Component id (slug)<input value={id} onChange={(e) => setId(e.target.value)} className="mono" /></label>
      <code className="path">{dir === '' ? '' : `${dir}/`}{id || '<id>'}/.archkeel.json</code>
      <label>Responsibility<input value={duty} onChange={(e) => setDuty(e.target.value)} /></label>
      <label><input type="checkbox" checked={planned} onChange={(e) => setPlanned(e.target.checked)} /> planned (not yet in code)</label>
      <div className="actions">
        <button className="primary" onClick={() => run({ kind: 'addComponent', parent, id: id.trim(), responsibility: duty.trim(), planned }) === null && done()}>Create</button>
        <button onClick={done}>Cancel</button>
      </div>
    </div>
  );
}
