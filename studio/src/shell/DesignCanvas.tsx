import { useRef, useState } from "react";
import type { DesignBoardProps } from "../design/contracts.js";
import type { ProjectionSkipped } from "../design/declared-interface.js";
import { UmlBoard } from "../design/UmlBoard.js";

const authoring = "Authoring needs the Contract Writer. Not available in this build.";
const edits = [
  { label: "Add component", icon: "⊞" },
  { label: "Add dependency", icon: "↗" },
  { label: "Add interface", icon: "⊢" },
  { label: "Add note", icon: "▤" },
  { label: "Undo", icon: "↶" },
  { label: "Redo", icon: "↷" },
];
type CanvasTool = "select" | "pan";

export function DesignCanvas({ board, dropped, skipped }: {
  board: DesignBoardProps | null; dropped: number; skipped: ProjectionSkipped;
}) {
  const [tool, setTool] = useState<CanvasTool>("select");
  const [position, setPosition] = useState({ x: 0, y: 0 });
  const start = useRef<{ x: number; y: number } | null>(null);

  return <div className="studio-design-canvas">
    <div className="studio-tools" role="group" aria-label="Diagram tools">
      <button type="button" aria-label="Select" title="Select" aria-pressed={tool === "select"}
        onClick={() => setTool("select")}>↖</button>
      <button type="button" aria-label="Pan" title="Pan" aria-pressed={tool === "pan"}
        onClick={() => setTool("pan")}>✥</button>
      <hr />
      {edits.map(({ label, icon }) =>
        <button key={label} type="button" aria-label={label} title={authoring} disabled>{icon}</button>)}
    </div>
    {board ? <div className="studio-canvas-view" style={{ transform: `translate(${position.x}px, ${position.y}px)` }}>
      <UmlBoard {...board} />
      {board.scope.members.length === 0 ? <p className="studio-canvas-note">No components in this scope.</p> : null}
    </div> : null}
    {tool === "pan" ? <div className="studio-pan-overlay" aria-hidden="true"
      onPointerDown={event => {
        if (event.button !== 0 || !event.isPrimary) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        start.current = { x: event.clientX - position.x, y: event.clientY - position.y };
      }}
      onPointerMove={event => {
        if (start.current && event.currentTarget.hasPointerCapture(event.pointerId)) {
          setPosition({ x: event.clientX - start.current.x, y: event.clientY - start.current.y });
        }
      }}
      onLostPointerCapture={() => { start.current = null; }} /> : null}
    {skipped.unresolvedComponents.length || skipped.unknownReferenceTargets.length ?
      <p className="studio-dependency-notice" role="note">
        Some declared interface records name an unknown {skipped.unresolvedComponents.length ? "component" : "type"} and are not drawn:{" "}
        {[...skipped.unresolvedComponents, ...skipped.unknownReferenceTargets].join(", ")}.
      </p> : null}
    {dropped ? <p className="studio-dependency-notice" role="note">
      {dropped} {dropped === 1 ? "dependency has" : "dependencies have"} an unknown end and cannot be drawn.
    </p> : null}
  </div>;
}
