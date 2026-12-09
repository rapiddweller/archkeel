import { describeEdit } from "../model/contract-edit-model.js";
import type { ContractDraft } from "./useContractDraft.js";

// The draft against the loaded revision: what waits to be saved, and what the Writer applied since Studio loaded.
export function ChangesView({ draft }: { draft: ContractDraft }) {
  return <div id="contract-changes" className="ce">
    <p>Loaded revision <code title={draft.tree?.revision}>{draft.tree?.revision.slice(0, 12) ?? "not read"}</code>.</p>
    <h3>Pending ({draft.draft.length})</h3>
    {draft.draft.length === 0 ? <p>No pending edit.</p> : <ol id="changes-pending">{draft.draft.map((edit, index) =>
      <li key={`${index}:${describeEdit(edit)}`}>{describeEdit(edit)}{" "}
        <button type="button" onClick={() => draft.unstage(index)}>Discard this edit</button></li>)}</ol>}
    <p className="ce-actions">
      <button type="button" id="changes-save" disabled={draft.busy || draft.draft.length === 0} onClick={() => void draft.save()}>Save</button>{" "}
      <button type="button" id="changes-discard" disabled={draft.busy || draft.draft.length === 0} onClick={draft.discard}>Discard all</button>
    </p>
    <h3>Saved in this session ({draft.applied.length})</h3>
    {draft.applied.length === 0 ? <p>Nothing saved yet.</p> : <ol id="changes-applied">{draft.applied.map(entry =>
      <li key={entry.to}>{describeEdit(entry.edit)} · <code title={entry.from}>{entry.from.slice(0, 8)}</code> → <code title={entry.to}>{entry.to.slice(0, 8)}</code> ·
        {" "}{entry.files.join(", ")}</li>)}</ol>}
    <p className="ce-note">The Writer applies each edit on the revision that it carries. The file shows the result; Studio keeps no copy.</p>
  </div>;
}
