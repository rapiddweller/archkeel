import type { Author, Edit } from '../contract/authoring';
import type { Tree } from '../contract/tree';

// SIMULATED MCP. No agent and no MCP server is connected. The buttons send typed
// edits through the same writer as the Inspector, with the revision the "agent" read,
// so they show the shared-writer and stale-revision behaviour (AC-02, AC-03).

export interface LogLine {
  who: Author | 'system';
  text: string;
}

interface Props {
  log: LogLine[];
  revision: number;
  tree: Tree;
  selected: string;
  scope: string;
  runAs: (author: Author, edit: Edit, expected: number) => string | null;
  onArrange: () => void;
  note: (who: LogLine['who'], text: string) => void;
}

function freeId(tree: Tree, base: string): string {
  for (let i = 1; ; i++) if (!tree.byId.has(`${base}-${i}`)) return `${base}-${i}`;
}

export function AgentPanel(p: Props) {
  const target = p.tree.byId.get(p.selected)!;
  const addComponent = () => {
    const parent = p.tree.byId.get(p.scope)?.children.length ? p.scope : (target.parent ?? p.tree.root);
    p.runAs('agent', { kind: 'addComponent', parent, id: freeId(p.tree, 'proposal'), responsibility: 'Proposed by the agent; needs a decision.', planned: true }, p.revision);
  };
  const addOperation = () => {
    const iface = target.doc.provides?.[0];
    const op = { name: `describe${(iface?.operations.length ?? 0) + 1}`, lifecycle: 'planned' as const, signature: { parameters: [{ name: 'id', type: 'text' }], returns: { optional: 'text' } } };
    const edit: Edit = iface
      ? { kind: 'putOperation', id: target.id, iface: iface.id, oldName: null, op }
      : { kind: 'putInterface', id: target.id, oldId: null, iface: { id: 'api', operations: [op] } };
    p.runAs('agent', edit, p.revision);
  };
  const stale = () => {
    p.note('agent', `target.read() was r${p.revision - 1}; the draft is r${p.revision}`);
    p.runAs('agent', { kind: 'setLayer', id: target.id, layer: 'stale' }, p.revision - 1);
  };
  return (
    <div className="agent">
      <div className="agent-head"><span className="dot sim" /> MCP collaboration <span className="badge">Simulated</span></div>
      <p className="muted">No live MCP connection. Agent edits use the shared writer and are refused on a stale revision.</p>
      <div className="agent-log">
        {p.log.slice(-6).map((l, i) => <div key={i} className={`log-${l.who}`}><b>{l.who}</b> {l.text}</div>)}
      </div>
      <div className="agent-actions">
        <button onClick={() => p.note('agent', `target.read() → r${p.revision}, ${p.tree.byId.size} components`)}>Agent: read target</button>
        <button onClick={addComponent}>Agent: propose component</button>
        <button onClick={addOperation}>Agent: add operation to {target.id}</button>
        <button onClick={p.onArrange}>Agent: arrange</button>
        <button onClick={stale}>Test stale edit</button>
      </div>
    </div>
  );
}
