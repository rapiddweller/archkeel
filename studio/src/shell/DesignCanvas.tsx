import { useEffect, useState } from "react";
import type { DesignBoardProps } from "../design-model/contracts.js";
import type { StudioItem } from "../model/studio-model.js";
import { UmlBoard } from "../uml/UmlBoard.js";

type CanvasTool = "select" | "pan" | "connect";

export interface ExistingGrantInfo {
  readonly through: readonly string[];
  readonly rationale: string;
}

export interface DesignAuthoringProps {
  readonly available: boolean;
  providerOperations(providerContractId: string): readonly string[];
  existingGrant(consumerContractId: string, providerContractId: string): ExistingGrantInfo | null;
  onAddComponent(input: { id: string; directory: string; responsibilities: readonly string[] }): void;
  onStageGrant(input: {
    consumerId: string;
    providerId: string;
    through: readonly string[];
    rationale: string;
    existing: boolean;
  }): void;
}

function contractIdOf(item: StudioItem): string {
  return item.id.startsWith("component:") ? item.id.slice("component:".length) : item.id;
}

function findScopeItem(board: DesignBoardProps, id: string): StudioItem | null {
  const all = [board.scope.owner, ...board.scope.members, ...board.scope.context];
  return all.find(item => item.id === id) ?? null;
}

export function DesignCanvas({ board, dropped, authoring }: {
  board: DesignBoardProps | null;
  dropped: number;
  authoring?: DesignAuthoringProps;
}) {
  const [tool, setTool] = useState<CanvasTool>("select");
  const [position, setPosition] = useState({ x: 0, y: 0 });
  // Where the pointer grabbed the canvas, relative to its position, while a drag runs.
  const [grab, setGrab] = useState<{ x: number; y: number } | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [newId, setNewId] = useState("");
  const [newDir, setNewDir] = useState("");
  const [newResp, setNewResp] = useState("");
  const [connectSource, setConnectSource] = useState<StudioItem | null>(null);
  const [connectTarget, setConnectTarget] = useState<StudioItem | null>(null);
  const [selectedOps, setSelectedOps] = useState<readonly string[]>([]);
  const [grantRationale, setGrantRationale] = useState("");
  const [grantExists, setGrantExists] = useState(false);

  const canAuthor = authoring?.available === true;

  function cancelConnect() {
    setConnectSource(null);
    setConnectTarget(null);
    setSelectedOps([]);
    setGrantRationale("");
    setGrantExists(false);
    setTool("select");
  }

  useEffect(() => {
    if (tool !== "connect" && !addOpen) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (addOpen) setAddOpen(false);
      else if (tool === "connect") cancelConnect();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [tool, addOpen]);

  const wrappedBoard: DesignBoardProps | null = board && tool === "connect" && canAuthor ? {
    ...board,
    onSelect(id) {
      if (!id) return;
      const item = findScopeItem(board, id);
      if (!item || item.kind !== "component") return;
      if (!connectSource) {
        setConnectSource(item);
        return;
      }
      if (connectSource.id === item.id) return;
      const consumerId = contractIdOf(connectSource);
      const providerId = contractIdOf(item);
      const existing = authoring.existingGrant(consumerId, providerId);
      setConnectTarget(item);
      setSelectedOps(existing ? [...existing.through] : []);
      setGrantRationale(existing?.rationale ?? "");
      setGrantExists(existing !== null);
    },
  } : board;

  const providerOps = connectTarget && authoring
    ? authoring.providerOperations(contractIdOf(connectTarget))
    : [];

  function toggleOp(op: string) {
    setSelectedOps(previous => previous.includes(op)
      ? previous.filter(entry => entry !== op)
      : [...previous, op]);
  }

  return <div className="studio-design-canvas">
    <div className="studio-tools" role="group" aria-label="Diagram tools">
      <button type="button" aria-label="Select" title="Select" aria-pressed={tool === "select"}
        onClick={() => { cancelConnect(); setTool("select"); }}>↖</button>
      <button type="button" aria-label="Pan" title="Pan" aria-pressed={tool === "pan"}
        onClick={() => { cancelConnect(); setTool("pan"); }}>✥</button>
      {canAuthor ? <>
        <hr />
        <button type="button" id="design-tool-add-component" aria-label="Add component" title="Add component"
          aria-pressed={addOpen} onClick={() => { setAddOpen(open => !open); if (tool === "connect") cancelConnect(); }}>+</button>
        <button type="button" id="design-tool-connect" aria-label="Connect components" title="Connect components (consumer → provider)"
          aria-pressed={tool === "connect"} onClick={() => {
            setAddOpen(false);
            if (tool === "connect") cancelConnect();
            else { setConnectSource(null); setConnectTarget(null); setTool("connect"); }
          }}>⇄</button>
      </> : null}
    </div>
    {tool === "connect" && !connectTarget ? <div className="studio-connect-banner" id="design-connect-banner" role="status">
      <span>
        {connectSource
          ? `Connect: select provider for ${connectSource.display_name ?? connectSource.name} (Esc to cancel)`
          : "Connect: select consumer component on the canvas (Esc to cancel)"}
      </span>
      <button type="button" onClick={cancelConnect}>Cancel</button>
    </div> : null}
    {addOpen && authoring ? <form className="studio-author-popover" id="design-add-component-form" aria-label="Add component"
      onSubmit={event => {
        event.preventDefault();
        const id = newId.trim();
        const directory = newDir.trim();
        const responsibilities = newResp.split("\n").map(line => line.trim()).filter(Boolean);
        if (!id || !directory) return;
        authoring.onAddComponent({ id, directory, responsibilities });
        setNewId("");
        setNewDir("");
        setNewResp("");
        setAddOpen(false);
      }}>
      <h3>Add component</h3>
      <label>Component ID
        <input id="design-add-id" type="text" value={newId} placeholder="e.g. billing"
          onChange={event => setNewId(event.currentTarget.value)} required />
      </label>
      <label>Directory
        <input id="design-add-dir" type="text" value={newDir} placeholder="e.g. src/billing"
          onChange={event => setNewDir(event.currentTarget.value)} required />
      </label>
      <label>Responsibilities (one per line)
        <textarea id="design-add-resp" rows={3} value={newResp} placeholder="Own invoice generation."
          onChange={event => setNewResp(event.currentTarget.value)} />
      </label>
      <div className="studio-author-actions">
        <button type="submit" id="design-add-submit">Stage component</button>
        <button type="button" onClick={() => setAddOpen(false)}>Cancel</button>
      </div>
    </form> : null}
    {connectSource && connectTarget && authoring ? <form className="studio-author-popover" id="design-connect-form"
      aria-label="Connect components" onSubmit={event => {
        event.preventDefault();
        authoring.onStageGrant({
          consumerId: contractIdOf(connectSource),
          providerId: contractIdOf(connectTarget),
          through: selectedOps,
          rationale: grantRationale.trim(),
          existing: grantExists,
        });
        cancelConnect();
      }}>
      <h3>{grantExists ? "Update grant" : "Add grant"}: {connectSource.display_name ?? connectSource.name} → {connectTarget.display_name ?? connectTarget.name}</h3>
      <fieldset className="studio-author-ops">
        <legend>Provider interface operations</legend>
        {providerOps.length > 0 ? providerOps.map(op => <label key={op} className="studio-author-check">
          <input type="checkbox" checked={selectedOps.includes(op)} onChange={() => toggleOp(op)} />
          <code>{op}</code>
        </label>) : <p className="studio-author-muted">Provider declares no interface operations yet (types only).</p>}
      </fieldset>
      <label>Rationale
        <input id="design-connect-rationale" type="text" value={grantRationale}
          placeholder="Why this consumer needs this provider."
          onChange={event => setGrantRationale(event.currentTarget.value)} required />
      </label>
      <div className="studio-author-actions">
        <button type="submit" id="design-connect-submit">{grantExists ? "Stage grant update" : "Stage grant"}</button>
        <button type="button" onClick={cancelConnect}>Cancel</button>
      </div>
    </form> : null}
    {wrappedBoard ? <div className="studio-canvas-view" style={{ transform: `translate(${position.x}px, ${position.y}px)` }}>
      <UmlBoard {...wrappedBoard} />
      {wrappedBoard.scope.members.length === 0 ? <p className="studio-canvas-note">No components in this scope.</p> : null}
    </div> : null}
    {tool === "pan" ? <div className="studio-pan-overlay" aria-hidden="true"
      onPointerDown={event => {
        if (event.button !== 0 || !event.isPrimary) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        setGrab({ x: event.clientX - position.x, y: event.clientY - position.y });
      }}
      onPointerMove={event => {
        if (grab && event.currentTarget.hasPointerCapture(event.pointerId)) {
          setPosition({ x: event.clientX - grab.x, y: event.clientY - grab.y });
        }
      }}
      onLostPointerCapture={() => setGrab(null)} /> : null}
    {dropped ? <p className="studio-dependency-notice" role="note">
      {dropped} {dropped === 1 ? "dependency has" : "dependencies have"} an unknown end and cannot be drawn.
    </p> : null}
  </div>;
}
