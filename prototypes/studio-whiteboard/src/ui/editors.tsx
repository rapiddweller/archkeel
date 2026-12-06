import { useState } from 'react';
import type { Edit } from '../contract/authoring';
import type { DataType, Field, Grant, Operation, TypeExpr } from '../contract/model';
import type { Tree } from '../contract/tree';
import { formatType, parseType } from '../contract/typeexpr';

// Forms for the typed parts of a node. A form edits a local copy and sends one
// typed Edit to the writer on Save; the writer validates it.

export type Run = (edit: Edit) => string | null;

interface Row {
  name: string;
  type: string;
  omittable: boolean;
}

const rowsOf = (fields: Field[]): Row[] => fields.map((f) => ({ name: f.name, type: formatType(f.type), omittable: f.omittable === true }));

function rowsToFields(rows: Row[]): Field[] {
  return rows.filter((r) => r.name.trim() !== '').map((r) => ({
    name: r.name.trim(),
    type: parseType(r.type),
    ...(r.omittable ? { omittable: true } : {}),
  }));
}

function RowsEditor({ rows, setRows, label }: { rows: Row[]; setRows: (r: Row[]) => void; label: string }) {
  const set = (i: number, patch: Partial<Row>) => setRows(rows.map((r, k) => (k === i ? { ...r, ...patch } : r)));
  return (
    <div className="rows">
      <div className="rows-head"><span>{label}</span><span>type</span><span title="omittable: may be absent">omit.</span><span /></div>
      {rows.map((r, i) => (
        <div className="row" key={i}>
          <input value={r.name} placeholder="name" onChange={(e) => set(i, { name: e.target.value })} />
          <input value={r.type} placeholder="text" className="mono" onChange={(e) => set(i, { type: e.target.value })} />
          <input type="checkbox" checked={r.omittable} onChange={(e) => set(i, { omittable: e.target.checked })} />
          <button className="icon" onClick={() => setRows(rows.filter((_, k) => k !== i))} aria-label="Remove">×</button>
        </div>
      ))}
      <button className="link" onClick={() => setRows([...rows, { name: '', type: 'text', omittable: false }])}>+ {label}</button>
    </div>
  );
}

function Failure({ text }: { text: string | null }) {
  return text ? <div className="refused">{text}</div> : null;
}

const parseList = (text: string): TypeExpr[] => text.split(';').map((s) => s.trim()).filter(Boolean).map(parseType);

export function OperationEditor(props: { owner: string; iface: string; op: Operation | null; run: Run; done: () => void }) {
  const { op } = props;
  const [name, setName] = useState(op?.name ?? '');
  const [typed, setTyped] = useState(op ? op.signature !== undefined : true);
  const [rows, setRows] = useState<Row[]>(rowsOf(op?.signature?.parameters ?? []));
  const [returns, setReturns] = useState(op?.signature ? formatType(op.signature.returns) : 'unit');
  const [errors, setErrors] = useState((op?.errors ?? []).map(formatType).join('; '));
  const [isAsync, setAsync] = useState(op?.async === true);
  const [planned, setPlanned] = useState(op?.lifecycle === 'planned');
  const [failure, setFailure] = useState<string | null>(null);
  const save = () => {
    try {
      const next: Operation = {
        ...(op ?? {}),
        name: name.trim(),
        ...(typed ? { signature: { parameters: rowsToFields(rows), returns: parseType(returns) } } : {}),
      };
      if (!typed) delete next.signature;
      const errs = parseList(errors);
      if (errs.length > 0) next.errors = errs;
      else delete next.errors;
      if (isAsync) next.async = true;
      else delete next.async;
      if (planned) next.lifecycle = 'planned';
      else delete next.lifecycle;
      const r = props.run({ kind: 'putOperation', id: props.owner, iface: props.iface, oldName: op?.name ?? null, op: next });
      setFailure(r);
      if (r === null) props.done();
    } catch (e) {
      setFailure(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <div className="form">
      <label>Operation name<input value={name} onChange={(e) => setName(e.target.value)} className="mono" /></label>
      <div className="checks">
        <label><input type="checkbox" checked={typed} onChange={(e) => setTyped(e.target.checked)} /> signature</label>
        <label><input type="checkbox" checked={isAsync} onChange={(e) => setAsync(e.target.checked)} /> async</label>
        <label><input type="checkbox" checked={planned} onChange={(e) => setPlanned(e.target.checked)} /> planned</label>
      </div>
      {typed && (
        <>
          <RowsEditor rows={rows} setRows={setRows} label="parameter" />
          <label>Returns<input value={returns} onChange={(e) => setReturns(e.target.value)} className="mono" /></label>
        </>
      )}
      <label>Errors (raise or reject; separate with ;)<input value={errors} onChange={(e) => setErrors(e.target.value)} className="mono" /></label>
      <p className="hint">Types: text · number · integer · bool · bytes · unit · Name · component.Name · optional&lt;T&gt; · list&lt;T&gt; · map&lt;K, V&gt; · result&lt;T, E&gt; · tuple&lt;A, B&gt;</p>
      <Failure text={failure} />
      <div className="actions"><button className="primary" onClick={save}>Save operation</button><button onClick={props.done}>Cancel</button></div>
    </div>
  );
}

export function TypeEditor(props: { owner: string; type: DataType | null; run: Run; done: () => void }) {
  const t = props.type;
  const [kind, setKind] = useState<DataType['kind']>(t?.kind ?? 'record');
  const [name, setName] = useState(t?.name ?? '');
  const [rows, setRows] = useState<Row[]>(t?.kind === 'record' ? rowsOf(t.fields) : [{ name: '', type: 'text', omittable: false }]);
  const variants = t?.kind === 'enumeration' && t.values.some((v) => typeof v !== 'string');
  const [values, setValues] = useState(t?.kind === 'enumeration' && !variants ? t.values.join(', ') : '');
  const [planned, setPlanned] = useState(t?.lifecycle === 'planned');
  const [failure, setFailure] = useState<string | null>(null);
  const save = () => {
    try {
      const keep = { ...(t?.binding ? { binding: t.binding } : {}), ...(t?.methods ? { methods: t.methods } : {}), ...(planned ? { lifecycle: 'planned' as const } : {}) };
      const next: DataType =
        kind === 'record'
          ? { kind, name: name.trim(), ...keep, fields: rowsToFields(rows) }
          : kind === 'enumeration'
            ? { kind, name: name.trim(), ...keep, values: variants && t?.kind === 'enumeration' ? t.values : values.split(',').map((v) => v.trim()).filter(Boolean) }
            : { kind, name: name.trim(), ...keep };
      const r = props.run({ kind: 'putType', id: props.owner, oldName: t?.name ?? null, type: next });
      setFailure(r);
      if (r === null) props.done();
    } catch (e) {
      setFailure(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <div className="form">
      <label>Type name<input value={name} onChange={(e) => setName(e.target.value)} className="mono" /></label>
      <div className="checks">
        {(['record', 'enumeration', 'opaque'] as const).map((k) => (
          <label key={k}><input type="radio" checked={kind === k} onChange={() => setKind(k)} /> {k}</label>
        ))}
        <label><input type="checkbox" checked={planned} onChange={(e) => setPlanned(e.target.checked)} /> planned</label>
      </div>
      {kind === 'record' && <RowsEditor rows={rows} setRows={setRows} label="field" />}
      {kind === 'enumeration' && (variants
        ? <p className="hint">This enumeration has variants with fields. The prototype keeps them unchanged; edit them in Contract JSON.</p>
        : <label>Values (separate with ,)<input value={values} onChange={(e) => setValues(e.target.value)} className="mono" /></label>)}
      {kind === 'opaque' && <p className="hint">Opaque: authorized by name; the shape is not declared.</p>}
      <Failure text={failure} />
      <div className="actions"><button className="primary" onClick={save}>Save type</button><button onClick={props.done}>Cancel</button></div>
    </div>
  );
}

export function GrantEditor(props: { tree: Tree; owner: string; grant: Grant | null; run: Run; done: () => void }) {
  const g = props.grant;
  const [provider, setProvider] = useState(g?.component ?? '');
  const [rationale, setRationale] = useState(g?.rationale ?? '');
  const [through, setThrough] = useState<Set<string>>(new Set(g?.through ?? []));
  const [required, setRequired] = useState(g?.obligation === 'required');
  const [planned, setPlanned] = useState(g?.lifecycle === 'planned');
  const [failure, setFailure] = useState<string | null>(null);
  const ops = (props.tree.byId.get(provider)?.doc.provides ?? []).flatMap((i) => i.operations.map((o) => `${i.id}.${o.name}`));
  const candidates = [...props.tree.byId.keys()].filter((id) => id !== props.owner).sort();
  const save = () => {
    const next: Grant = {
      ...(g ?? {}),
      component: provider,
      rationale: rationale.trim(),
      through: ops.filter((o) => through.has(o)),
    };
    if (required) next.obligation = 'required';
    else delete next.obligation;
    if (planned) next.lifecycle = 'planned';
    else delete next.lifecycle;
    const r = props.run({ kind: 'putGrant', id: props.owner, grant: next });
    setFailure(r);
    if (r === null) props.done();
  };
  return (
    <div className="form">
      <label>Provider
        <select value={provider} disabled={g !== null} onChange={(e) => { setProvider(e.target.value); setThrough(new Set()); }}>
          <option value="">choose…</option>
          {candidates.map((c) => <option key={c} value={c}>{c}</option>)}
        </select>
      </label>
      <label>Rationale<input value={rationale} onChange={(e) => setRationale(e.target.value)} /></label>
      <fieldset>
        <legend>through (allowed operations; none = types only)</legend>
        {ops.length === 0 && <p className="hint">The provider declares no operation.</p>}
        {ops.map((o) => (
          <label key={o} className="mono"><input type="checkbox" checked={through.has(o)} onChange={(e) => {
            const next = new Set(through);
            if (e.target.checked) next.add(o);
            else next.delete(o);
            setThrough(next);
          }} /> {o}</label>
        ))}
      </fieldset>
      <div className="checks">
        <label title="The consumer must use this provider by design"><input type="checkbox" checked={required} onChange={(e) => setRequired(e.target.checked)} /> obligation: required</label>
        <label><input type="checkbox" checked={planned} onChange={(e) => setPlanned(e.target.checked)} /> planned</label>
      </div>
      <Failure text={failure} />
      <div className="actions"><button className="primary" onClick={save} disabled={provider === ''}>Save grant</button><button onClick={props.done}>Cancel</button></div>
    </div>
  );
}
