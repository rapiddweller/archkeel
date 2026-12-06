import { ReactFlowProvider } from '@xyflow/react';
import { useCallback, useMemo, useRef, useState } from 'react';
import { apply, placeCards, type Author, type Draft, type Edit } from '../contract/authoring';
import { fromBundle, toBundle } from '../contract/bundle';
import type { ContractFiles } from '../contract/model';
import { ancestors, buildTree } from '../contract/tree';
import { validate } from '../contract/validate';
import { WORKSPACES } from '../contract/workspaces';
import { changes } from '../views/changes';
import { project, type Card, type ViewKind } from '../views/project';
import { AgentPanel, type LogLine } from './AgentPanel';
import { Board } from './Board';
import { Inspector } from './Inspector';
import { TreePanel } from './TreePanel';

const VIEWS: { kind: ViewKind; label: string }[] = [
  { kind: 'system', label: 'System' },
  { kind: 'components', label: 'Components' },
  { kind: 'internal', label: 'Internal' },
  { kind: 'interface', label: 'Interface' },
];

type Tab = 'inspector' | 'json' | 'changes' | 'problems';

interface Session {
  title: string;
  provenance: string;
  baseline: ContractFiles;
  draft: Draft;
  past: ContractFiles[];
  future: ContractFiles[];
}

const open = (title: string, provenance: string, files: ContractFiles): Session => ({ title, provenance, baseline: files, draft: { files, revision: 1 }, past: [], future: [] });

export function App() {
  const first = WORKSPACES[0]!;
  const [s, setS] = useState<Session>(() => open(first.title, first.provenance, first.files));
  const [view, setView] = useState<ViewKind>('system');
  const [selected, setSelected] = useState<string>('core');
  const [focus, setFocus] = useState<string | null>('core');
  const [tab, setTab] = useState<Tab>('inspector');
  const [typeDepth, setTypeDepth] = useState(2);
  const [arrangeTick, setArrangeTick] = useState(0);
  const [log, setLog] = useState<LogLine[]>([{ who: 'system', text: 'Ready · simulated MCP: the agent calls the same writer as the Inspector.' }]);
  const fileInput = useRef<HTMLInputElement>(null);

  const tree = useMemo(() => buildTree(s.draft.files), [s.draft.files]);
  const sel = tree.byId.has(selected) ? selected : tree.root;
  const diagram = useMemo(() => project(tree, view, sel, typeDepth), [tree, view, sel, typeDepth]);
  const problems = useMemo(() => validate(s.draft.files), [s.draft.files]);
  const diff = useMemo(() => changes(s.baseline, s.draft.files), [s.baseline, s.draft.files]);
  const changeOf = useCallback((cardId: string) => diff.find((d) => d.cardId === cardId)?.change, [diff]);
  const scopeDir = tree.byId.get(diagram.scope)?.dir ?? '';
  const saved = useMemo(() => {
    const m = new Map<string, { x: number; y: number }>();
    // Read every layout file, the scope's own last, so it wins (layout location is an open point).
    const dirs = Object.keys(s.draft.files.layouts).sort((a, b) => Number(a === scopeDir) - Number(b === scopeDir));
    for (const d of dirs) for (const p of s.draft.files.layouts[d]!.positions) m.set(p.id, p);
    return m;
  }, [s.draft.files.layouts, scopeDir]);

  const note = (who: LogLine['who'], text: string) => setLog((l) => [...l.slice(-40), { who, text }]);

  const runAs = (author: Author, edit: Edit, expected: number): string | null => {
    const out = apply(s.draft, edit, expected, author);
    if (!out.ok) {
      note(author, `refused ${edit.kind}: ${out.reason}`);
      return out.reason;
    }
    setS((cur) => ({ ...cur, draft: out.draft, past: [...cur.past, cur.draft.files], future: [] }));
    note(author, `${edit.kind} → r${out.draft.revision}`);
    if (edit.kind === 'addComponent' && author === 'architect') setSelected(edit.id);
    return null;
  };
  const run = (edit: Edit) => runAs('architect', edit, s.draft.revision);

  const restore = (dir: 'undo' | 'redo') => setS((cur) => {
    const stack = dir === 'undo' ? cur.past : cur.future;
    const files = stack[stack.length - 1];
    if (!files) return cur;
    // Undo writes a new revision with the older content: a revision number is never reused.
    return dir === 'undo'
      ? { ...cur, draft: { files, revision: cur.draft.revision + 1 }, past: cur.past.slice(0, -1), future: [...cur.future, cur.draft.files] }
      : { ...cur, draft: { files, revision: cur.draft.revision + 1 }, future: cur.future.slice(0, -1), past: [...cur.past, cur.draft.files] };
  });

  const select = (card: Card) => {
    const owner = card.kind === 'interface' || card.kind === 'datatype' ? card.owner : card.node;
    setSelected(owner);
    setFocus(card.id);
    setTab('inspector');
  };
  const selectComponent = (id: string) => {
    setSelected(id);
    setFocus(id);
  };
  const drill = (id: string) => {
    selectComponent(id);
    setView(tree.byId.get(id)?.children.length ? 'internal' : 'interface');
  };
  const place = (positions: { id: string; x: number; y: number }[]) =>
    setS((cur) => ({ ...cur, draft: { ...cur.draft, files: placeCards(cur.draft.files, diagram.scope, positions) } }));
  const arrange = () => {
    setS((cur) => {
      const layouts = { ...cur.draft.files.layouts };
      for (const d of Object.keys(layouts)) {
        const ids = new Set(diagram.cards.map((c) => c.id));
        layouts[d] = { ...layouts[d]!, positions: layouts[d]!.positions.filter((p) => !ids.has(p.id)) };
      }
      return { ...cur, draft: { ...cur.draft, files: { ...cur.draft.files, layouts } } };
    });
    setArrangeTick((t) => t + 1);
  };

  const download = () => {
    const blob = new Blob([JSON.stringify(toBundle(s.draft.files), null, 2)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `${tree.root}-contract-tree-r${s.draft.revision}.json`;
    a.click();
    URL.revokeObjectURL(a.href);
  };
  const load = async (file: File) => {
    try {
      const files = fromBundle(JSON.parse(await file.text()));
      buildTree(files);
      setS(open(file.name, `Loaded from ${file.name}`, files));
      note('system', `loaded ${file.name}: ${validate(files).length} problem(s)`);
    } catch (e) {
      note('system', `load refused: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const doc = tree.byId.get(sel)?.doc;
  return (
    <div className="app">
      <header className="top">
        <div className="brand">◈ ArchKeel <span>/ Studio</span></div>
        <select className="ws" value={WORKSPACES.find((w) => w.title === s.title)?.key ?? ''} onChange={(e) => {
          const w = WORKSPACES.find((x) => x.key === e.target.value)!;
          setS(open(w.title, w.provenance, w.files));
          setSelected(buildTree(w.files).root);
          setView('system');
        }}>
          {!WORKSPACES.some((w) => w.title === s.title) && <option value="">{s.title}</option>}
          {WORKSPACES.map((w) => <option key={w.key} value={w.key}>{w.title}</option>)}
        </select>
        <span className="spacer" />
        <span className="badge">PROTOTYPE · contract v6 draft</span>
        <button onClick={() => restore('undo')} disabled={s.past.length === 0} title="Undo">↶</button>
        <button onClick={() => restore('redo')} disabled={s.future.length === 0} title="Redo">↷</button>
        <button onClick={() => fileInput.current?.click()}>Load</button>
        <input ref={fileInput} type="file" accept="application/json" hidden onChange={(e) => e.target.files?.[0] && load(e.target.files[0])} />
        <button className="primary" onClick={download}>Export contract tree</button>
      </header>
      <nav className="views">
        <span className="crumbs">{ancestors(tree, sel).reverse().map((a) => <button key={a} className="link" onClick={() => selectComponent(a)}>{a} /</button>)} <b>{sel}</b></span>
        <span className="spacer" />
        <span className="muted">UML diagrams</span>
        {VIEWS.map((v) => <button key={v.kind} className={view === v.kind ? 'tab active' : 'tab'} onClick={() => setView(v.kind)}>{v.label}</button>)}
      </nav>
      <main className="body">
        <aside className="left">
          <TreePanel tree={tree} selected={sel} onSelect={selectComponent} />
          <div className="legend">
            <h3>States</h3>
            <p><span className="state declared">declared</span> in the contract (intent)</p>
            <p><span className="state planned">planned</span> declared, not yet in code</p>
            <p><span className="state na">observed</span> needs a Discovery snapshot · none loaded</p>
            <p><span className="state na">verified</span> needs an Eval result · none loaded</p>
            <h3>Workspace</h3>
            <p className="muted">{s.provenance}</p>
          </div>
        </aside>
        <section className="canvas">
          <div className="canvas-title">
            <b>{diagram.title}</b>
            <span className="muted">Target · declared intent · no source verification</span>
            {view === 'interface' && (
              <label className="depth">type depth
                <select value={typeDepth} onChange={(e) => setTypeDepth(Number(e.target.value))}>{[1, 2, 3, 4].map((d) => <option key={d}>{d}</option>)}</select>
              </label>
            )}
            <button onClick={arrange} title="ELK layout; clears stored positions of these cards">Arrange</button>
          </div>
          <ReactFlowProvider>
            <Board tree={tree} diagram={diagram} saved={saved} changeOf={changeOf} selectedCard={focus} arrangeTick={arrangeTick}
              onSelect={select} onDrill={drill} onPlace={place} />
          </ReactFlowProvider>
          <div className="edge-legend">
            <span><i className="l dep" /> dependency → provider (grant, label = through)</span>
            <span><i className="l req" /> «requires» obligation</span>
            <span><i className="l real" /> realization</span>
            <span><i className="l ref" /> type reference</span>
            <span><i className="l ctx" /> outside scope</span>
          </div>
        </section>
        <aside className="right">
          <div className="tabs">
            <button className={tab === 'inspector' ? 'active' : ''} onClick={() => setTab('inspector')}>Inspector</button>
            <button className={tab === 'json' ? 'active' : ''} onClick={() => setTab('json')}>Contract JSON</button>
            <button className={tab === 'changes' ? 'active' : ''} onClick={() => setTab('changes')}>Changes {diff.length > 0 && <span className="count">{diff.length}</span>}</button>
            <button className={tab === 'problems' ? 'active' : ''} onClick={() => setTab('problems')}>Problems {problems.length > 0 && <span className="count bad">{problems.length}</span>}</button>
          </div>
          <div className="tab-body">
            {tab === 'inspector' && (
              <Inspector tree={tree} id={sel} focus={focus} run={run} onSelect={selectComponent}
                onFocusType={(owner, name) => { setFocus(`dt:${owner}.${name}`); if (view !== 'interface') setView('interface'); }} />
            )}
            {tab === 'json' && (
              <div className="json">
                <code className="path">{tree.byId.get(sel)?.dir || '.'}/.archkeel.json · r{s.draft.revision}</code>
                <pre>{JSON.stringify(doc, null, 2)}</pre>
                {s.draft.files.layouts[tree.byId.get(sel)?.dir ?? ''] && (
                  <>
                    <code className="path">.archkeel.layout.json (outside the revision)</code>
                    <pre>{JSON.stringify(s.draft.files.layouts[tree.byId.get(sel)?.dir ?? ''], null, 2)}</pre>
                  </>
                )}
              </div>
            )}
            {tab === 'changes' && (
              <div className="changes">
                <p className="muted">Draft r{s.draft.revision} against the loaded revision. Declarations only; this is not a verification.</p>
                {diff.length === 0 && <p>No change.</p>}
                {diff.map((d) => <div key={`${d.change}${d.what}`} className={`change change-${d.change}`}>{d.change} {d.what}</div>)}
                <button disabled={diff.length === 0 || problems.length > 0} onClick={() => {
                  setS((cur) => ({ ...cur, baseline: cur.draft.files }));
                  note('architect', `marked r${s.draft.revision} as the reviewed baseline (simulated authorization)`);
                }}>Mark r{s.draft.revision} as reviewed baseline (simulated)</button>
              </div>
            )}
            {tab === 'problems' && (
              <div className="problems">
                <p className="muted">Schema: docs/review/contract-minimal/contract.schema.json (ajv). Semantic: SM1, SM2, SM3, SM6, SM8, SM9 (prototype check, not Core).</p>
                {problems.length === 0 && <p>No problem.</p>}
                {problems.map((p, i) => <div key={i} className="problem"><code>{p.file}</code> {p.message}</div>)}
              </div>
            )}
          </div>
          <AgentPanel log={log} revision={s.draft.revision} tree={tree} selected={sel} scope={diagram.scope}
            runAs={runAs} onArrange={arrange} note={note} />
        </aside>
      </main>
      <footer className="status">
        <span className="dot" /> Local prototype · draft r{s.draft.revision} · {tree.byId.size} components · {problems.length} problem(s) · No observation · No verification
        <span className="spacer" />
        Click to select · drag to arrange · double-click to drill down
      </footer>
    </div>
  );
}
