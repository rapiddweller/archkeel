import { useState } from 'react';
import type { Tree } from '../contract/tree';

interface Props {
  tree: Tree;
  selected: string;
  onSelect: (id: string) => void;
}

export function TreePanel({ tree, selected, onSelect }: Props) {
  const [filter, setFilter] = useState('');
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const match = (id: string): boolean => id.includes(filter.toLowerCase()) || tree.byId.get(id)!.children.some(match);
  const row = (id: string) => {
    const n = tree.byId.get(id)!;
    if (filter && !match(id)) return null;
    const open = !closed.has(id) || filter !== '';
    return (
      <li key={id}>
        <div className={`tree-row${id === selected ? ' active' : ''}`} style={{ paddingLeft: 8 + n.depth * 14 }}>
          {n.children.length > 0 ? (
            <button className="twist" aria-label={open ? 'Fold' : 'Unfold'} onClick={() => setClosed((s) => {
              const next = new Set(s);
              if (next.has(id)) next.delete(id);
              else next.add(id);
              return next;
            })}>{open ? '▾' : '▸'}</button>
          ) : <span className="twist leaf">⊞</span>}
          <button className="tree-name" onClick={() => onSelect(id)} title={`${n.dir || '.'}/.archkeel.json`}>
            {id}
            {n.doc.lifecycle === 'planned' && <span className="state planned">planned</span>}
          </button>
        </div>
        {open && n.children.length > 0 && <ul>{n.children.map(row)}</ul>}
      </li>
    );
  };
  return (
    <div className="tree">
      <h3>Architecture tree</h3>
      <input className="search" placeholder="Find component…" value={filter} onChange={(e) => setFilter(e.target.value)} />
      <ul>{row(tree.root)}</ul>
    </div>
  );
}
