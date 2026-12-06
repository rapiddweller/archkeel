import { Handle, Position, type NodeProps, type Node } from '@xyflow/react';
import type { ContractNode } from '../contract/model';
import { resolveType, type Tree } from '../contract/tree';
import { umlType } from '../contract/typeexpr';
import type { Change } from '../views/changes';
import { FIELD_LIMIT, operationLabel } from '../views/layout';
import type { Card } from '../views/project';

// One React Flow node type per UML element. A card reads its text from the contract
// at render time; it holds no copy of the declaration.

export interface CardData extends Record<string, unknown> {
  card: Card;
  tree: Tree;
  change: Change | undefined;
  selected: boolean;
  drill: (id: string) => void;
}

export type CardNode = Node<CardData>;

const handles = (
  <>
    <Handle type="target" position={Position.Top} className="handle" />
    <Handle type="source" position={Position.Bottom} className="handle" />
    <Handle type="target" position={Position.Left} id="l" className="handle" />
    <Handle type="source" position={Position.Right} id="r" className="handle" />
  </>
);

function State({ doc }: { doc: ContractNode | undefined }) {
  return <span className={`state ${doc?.lifecycle === 'planned' ? 'planned' : 'declared'}`}>{doc?.lifecycle === 'planned' ? 'planned' : 'declared'}</span>;
}

const frameClass = (d: CardData, extra: string) =>
  ['card', extra, d.selected ? 'selected' : '', d.change ? `change-${d.change}` : ''].filter(Boolean).join(' ');

export function ComponentCard({ data }: NodeProps<CardNode>) {
  if (data.card.kind !== 'component') return null;
  const n = data.tree.byId.get(data.card.node);
  const context = data.card.context;
  return (
    <div className={frameClass(data, `component${context ? ' context' : ''}${n?.doc.lifecycle === 'planned' ? ' is-planned' : ''}`)}>
      {handles}
      <div className="stereo">«component»{context ? ' · outside scope' : ''}</div>
      <div className="title">{n?.id}</div>
      <div className="duty">{n?.doc.responsibilities[0] ?? ''}</div>
      <div className="foot">
        <State doc={n?.doc} />
        {(n?.doc.provides?.length ?? 0) > 0 && <span className="pill">{n!.doc.provides!.reduce((k, i) => k + i.operations.length, 0)} ops</span>}
        {(n?.doc.types?.length ?? 0) > 0 && <span className="pill">{n!.doc.types!.length} types</span>}
        {(n?.children.length ?? 0) > 0 && (
          <button className="drill nodrag" title="Open internal view" onClick={(e) => { e.stopPropagation(); data.drill(n!.id); }}>
            ↗ {n!.children.length}
          </button>
        )}
      </div>
      <svg className="uml-icon" width="20" height="16" viewBox="0 0 20 16" aria-hidden>
        <rect x="4" y="1" width="15" height="14" fill="none" stroke="currentColor" />
        <rect x="1" y="4" width="6" height="3" fill="var(--card)" stroke="currentColor" />
        <rect x="1" y="9" width="6" height="3" fill="var(--card)" stroke="currentColor" />
      </svg>
    </div>
  );
}

export function FrameCard({ data }: NodeProps<CardNode>) {
  if (data.card.kind !== 'frame') return null;
  const n = data.tree.byId.get(data.card.node);
  return (
    <div className={frameClass(data, 'frame')}>
      {handles}
      <div className="stereo">«component» boundary</div>
      <div className="title">{n?.id}</div>
      <div className="duty">{n?.doc.responsibilities[0] ?? ''}</div>
    </div>
  );
}

export function InterfaceCard({ data }: NodeProps<CardNode>) {
  if (data.card.kind !== 'interface') return null;
  const { owner, iface, context } = data.card;
  const i = data.tree.byId.get(owner)?.doc.provides?.find((x) => x.id === iface);
  return (
    <div className={frameClass(data, `interface${context ? ' context' : ''}`)}>
      {handles}
      <div className="stereo">«interface» · {owner}</div>
      <div className="title">{iface}</div>
      <ul className="members">
        {i?.operations.map((op) => {
          const label = operationLabel(op);
          const planned = op.lifecycle === 'planned';
          const long = label.length > 46 && op.signature;
          return (
            <li key={op.name} className={planned ? 'planned' : ''}>
              {long ? (
                <>
                  <span className="op">+ {op.name}(</span>
                  {op.signature!.parameters.map((p) => (
                    <span key={p.name} className="param">{p.name}{p.omittable ? '?' : ''}: {umlType(p.type)},</span>
                  ))}
                  <span className="op">): {op.async ? `Promise<${umlType(op.signature!.returns)}>` : umlType(op.signature!.returns)}</span>
                </>
              ) : (
                <span className="op-inline">+ {label}</span>
              )}
              {op.errors && <span className="raises op"> raises {op.errors.map(umlType).join(', ')}</span>}
              {!op.signature && <span className="gap" title="SM10: an operation without a signature is a coverage gap"> · no signature</span>}
              {planned && <span className="state planned">planned</span>}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function DataTypeCard({ data }: NodeProps<CardNode>) {
  if (data.card.kind !== 'datatype') return null;
  const { owner, name, context } = data.card;
  const t = resolveType(data.tree, owner, name)?.type;
  const rows: string[] = !t
    ? []
    : t.kind === 'record'
      ? t.fields.map((f) => `${f.name}${f.omittable ? '?' : ''}: ${umlType(f.type)}`)
      : t.kind === 'enumeration'
        ? t.values.map((v) => (typeof v === 'string' ? v : `${v.name}(${v.fields.map((f) => f.name).join(', ')})`))
        : ['opaque: shape not declared'];
  const stereo = t?.kind === 'enumeration' ? '«enumeration»' : '«dataType»';
  return (
    <div className={frameClass(data, `datatype${context ? ' context' : ''}${t?.lifecycle === 'planned' ? ' is-planned' : ''}`)}>
      {handles}
      <div className="stereo">{stereo} · {owner}</div>
      <div className="title">{name}</div>
      <ul className="members">
        {rows.slice(0, FIELD_LIMIT).map((r) => <li key={r}>{r}</li>)}
      </ul>
      {rows.length > FIELD_LIMIT && <div className="more">{FIELD_LIMIT} of {rows.length} — select for all</div>}
    </div>
  );
}

export const nodeTypes = { component: ComponentCard, frame: FrameCard, interface: InterfaceCard, datatype: DataTypeCard };
