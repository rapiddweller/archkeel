import { type ReactNode, useEffect, useRef, useState } from "react";
import type { DesignBoardProps } from "../design-model/contracts.js";
import { memberLabels, type MemberUse } from "../model/review-model.js";
import type { StudioItem } from "../model/studio-model.js";
import { UmlBoard } from "../uml/UmlBoard.js";

type CanvasTool = "select" | "pan" | "connect";

interface ExistingGrantInfo {
  readonly through: readonly string[];
  readonly rationale: string;
  readonly planned?: boolean;
  readonly otherPermissions?: string;
}

export interface DesignAuthoringProps {
  readonly available: boolean;
  providerOperations(providerContractId: string): readonly string[];
  providerInterfaces(providerContractId: string): readonly { id: string; uses?: readonly MemberUse[] }[];
  existingGrant(consumerContractId: string, providerContractId: string): ExistingGrantInfo | null;
  renderComponentForm(parentId: string, close: () => void): ReactNode;
  readonly pendingComponents: ReactNode;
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
  const [addParent, setAddParent] = useState<string | null>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const addOpen = addParent !== null;
  function closeAdd() {
    setAddParent(null);
    addButton.current?.focus();
  }
  const [connectSource, setConnectSource] = useState<StudioItem | null>(null);
  const [connectTarget, setConnectTarget] = useState<StudioItem | null>(null);
  const [selectedOps, setSelectedOps] = useState<readonly string[]>([]);
  const [grantRationale, setGrantRationale] = useState("");
  const [currentGrant, setCurrentGrant] = useState<ExistingGrantInfo | null>(null);

  const canAuthor = authoring?.available === true;

  function cancelConnect() {
    setConnectSource(null);
    setConnectTarget(null);
    setSelectedOps([]);
    setGrantRationale("");
    setCurrentGrant(null);
    setTool("select");
  }

  useEffect(() => {
    if (tool !== "connect" && !addOpen) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (addOpen) closeAdd();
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
      setCurrentGrant(existing);
    },
  } : board;

  const providerOps = connectTarget && authoring
    ? authoring.providerOperations(contractIdOf(connectTarget))
    : [];
  const providerInterfaces = connectTarget && authoring
    ? authoring.providerInterfaces(contractIdOf(connectTarget)) : [];

  function toggleOp(op: string) {
    setSelectedOps(previous => previous.includes(op)
      ? previous.filter(entry => entry !== op)
      : [...previous, op]);
  }

  return <div className="studio-design-canvas">
    <div className="studio-tools" role="group" aria-label="Diagram tools">
      <button type="button" aria-label="Select" title="Select" aria-pressed={tool === "select"}
        onClick={() => { cancelConnect(); setTool("select"); }}><svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
          <path d="M3 2l13 8-6 1-3 6Z" /></svg></button>
      <button type="button" aria-label="Pan" title="Pan" aria-pressed={tool === "pan"}
        onClick={() => { cancelConnect(); setTool("pan"); }}><svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
          <path d="M2 10h16M10 2v16M5 7l-3 3 3 3M15 7l3 3-3 3M7 5l3-3 3 3M7 15l3 3 3-3" /></svg></button>
      {canAuthor ? <>
        <hr />
        <button type="button" id="design-tool-add-component" aria-label="Add component" title="Add component"
          ref={addButton} aria-expanded={addOpen} aria-controls={addOpen ? "design-add-component-form" : undefined}
          onClick={() => {
            if (addOpen) return closeAdd();
            if (tool === "connect") cancelConnect();
            const parent = board?.selectedId ? findScopeItem(board, board.selectedId) : null;
            setAddParent(board ? contractIdOf(parent?.kind === "component" ? parent : board.scope.owner) : "");
          }}>+</button>
        <button type="button" id="design-tool-connect" aria-label="Connect components" title="Connect components (consumer → provider)"
          aria-pressed={tool === "connect"} onClick={() => {
            setAddParent(null);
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
    {addOpen && canAuthor ? authoring.renderComponentForm(addParent, closeAdd) : null}
    {connectSource && connectTarget && authoring ? <form className="studio-author-popover" id="design-connect-form"
      aria-label="Connect components" onSubmit={event => {
        event.preventDefault();
        authoring.onStageGrant({
          consumerId: contractIdOf(connectSource),
          providerId: contractIdOf(connectTarget),
          through: selectedOps,
          rationale: grantRationale.trim(),
           existing: currentGrant !== null,
        });
        cancelConnect();
      }}>
      <h3>{currentGrant ? "Update grant" : "Add grant"}: {connectSource.display_name ?? connectSource.name} → {connectTarget.display_name ?? connectTarget.name}</h3>
      {currentGrant?.planned ? <p>This grant is planned and is not active.</p> : null}
      {currentGrant?.otherPermissions && <p>{currentGrant.otherPermissions}</p>}
      <fieldset className="studio-author-ops">
        <legend>Provider interfaces and operations</legend>
        <p>Whole interfaces include future active operations.</p>
        <p>Select operations separately to keep them when you remove a whole interface.</p>
        {providerOps.length > 0 ? providerOps.map(op => <label key={op} className="studio-author-check">
          <input type="checkbox" checked={selectedOps.includes(op)} onChange={() => toggleOp(op)} />
          <code>{op}</code>
        </label>) : <p className="studio-author-muted">Provider declares no interfaces.</p>}
        {selectedOps.filter(op => !providerOps.includes(op)).map(op => <label key={op} className="studio-author-check">
          <input type="checkbox" checked onChange={() => toggleOp(op)} /><code>{op}</code> (not offered)
        </label>)}
        {providerInterfaces.filter(face => selectedOps.includes(face.id)).flatMap(face =>
          (face.uses ?? []).map(use => <p key={`${face.id}:${use.type}`}>
            {face.id} includes {use.type}: {memberLabels(use).join(", ")}.
          </p>))}
      </fieldset>
      <label>Rationale
        <input id="design-connect-rationale" type="text" value={grantRationale}
          placeholder="Why this consumer needs this provider."
          onChange={event => setGrantRationale(event.currentTarget.value)} required />
      </label>
      <div className="studio-author-actions">
        <button type="submit" id="design-connect-submit">{currentGrant ? "Stage grant update" : "Stage grant"}</button>
        <button type="button" onClick={cancelConnect}>Cancel</button>
      </div>
    </form> : null}
    {wrappedBoard ? <div className="studio-canvas-view">
      {authoring?.pendingComponents}
      <UmlBoard {...wrappedBoard} panMode={tool === "pan"} />
      {wrappedBoard.scope.view !== "interface" && wrappedBoard.scope.members.length === 0 ? <p className="studio-canvas-note">No saved components in this scope.</p> : null}
    </div> : null}
    {dropped ? <p className="studio-dependency-notice" role="note">
      {dropped} {dropped === 1 ? "dependency has" : "dependencies have"} an unknown end and cannot be drawn.
    </p> : null}
  </div>;
}
