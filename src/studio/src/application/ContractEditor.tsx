import { useMemo, useState } from "react";
import type { ContractEdit, NodeDocument } from "../model/contract-edit-model.js";
import { editState } from "../model/contract-edit-model.js";
import { Choose, Field } from "./ContractFields.js";
import { DependencyEditor, InterfaceEditor } from "./ContractStructure.js";
import type { ContractDraft } from "./useContractDraft.js";

const STATE_TEXT = {
  loaded: "Loaded. Nothing is changed.", unsaved: "Unsaved changes. Nothing is written yet.", saving: "Saving…",
  saved: "Saved to the working tree as a draft. Not authorized.",
  conflict: "Conflict: the Contract changed on disk. Nothing was overwritten.",
  invalid: "Refused: the Contract would be invalid. Nothing was written.", failed: "Not saved. The Contract on disk is unchanged.",
  unknown: "Unknown: the answer was lost. The Contract on disk changed; check the files.",
} as const;

// Responsibilities, forbidden responsibilities, layer and lifecycle of one component.
function ComponentFields({ component, document, stage }: {
  component: string; document: NodeDocument; stage(edit: ContractEdit): void;
}) {
  const [text, setText] = useState("");
  const [forbidden, setForbidden] = useState("");
  const [layer, setLayer] = useState("");
  const [lifecycle, setLifecycle] = useState("");
  return <>
    <h3>Responsibilities</h3>
    <ul id="ce-responsibilities">{(document.responsibilities ?? []).map(entry => <li key={entry}>{entry}{" "}
      <button type="button" onClick={() => stage({ op: "remove_responsibility", component, text: entry })}>Remove</button></li>)}</ul>
    <Field id="ce-resp-text" label="New responsibility" value={text} onChange={setText} />
    <button type="button" id="ce-resp-add" onClick={() => { stage({ op: "add_responsibility", component, text }); setText(""); }}>
      Add responsibility</button>
    <h3>Forbidden responsibilities</h3>
    <ul id="ce-forbidden">{(document.forbidden_responsibilities ?? []).map(entry => <li key={entry}>{entry}{" "}
      <button type="button" onClick={() => stage({ op: "remove_forbidden_responsibility", component, text: entry })}>
        Remove</button></li>)}</ul>
    <Field id="ce-forbid-text" label="New forbidden responsibility" value={forbidden} onChange={setForbidden} />
    <button type="button" id="ce-forbid-add"
      onClick={() => { stage({ op: "add_forbidden_responsibility", component, text: forbidden }); setForbidden(""); }}>
      Add forbidden responsibility</button>
    <h3>Layer and lifecycle</h3>
    <p id="ce-fixed">Layer: {document.layer ?? "none"} · Lifecycle: {document.lifecycle ?? "built"}</p>
    <Field id="ce-layer" label="Layer" value={layer} onChange={setLayer} />
    <button type="button" id="ce-layer-set" onClick={() => stage({ op: "set_layer", component, layer: layer.trim() || null })}>
      {layer.trim() ? "Set layer" : "Clear layer"}</button>
    <Choose id="ce-lifecycle" label="Lifecycle" value={lifecycle} options={["built", "planned"]} onChange={setLifecycle} />
    <button type="button" id="ce-lifecycle-set" disabled={lifecycle === ""}
      onClick={() => stage({ op: "set_lifecycle", component, lifecycle: lifecycle === "planned" ? "planned" : null })}>
      Set lifecycle</button>
  </>;
}

// Each form stages ONE typed edit. The Writer is the only judge: no field is checked here.
export function ContractEditor({ draft, hint, enforcement }: { draft: ContractDraft; hint: string | null; enforcement: string }) {
  const documents = useMemo(() => Object.values(draft.tree?.documents ?? {}), [draft.tree]);
  const ids = documents.map(document => document.id);
  const { chosen, setChosen } = draft;
  const [newDirectory, setNewDirectory] = useState("");
  const [newId, setNewId] = useState("");
  const [newResponsibilities, setNewResponsibilities] = useState("");
  const component = ids.includes(chosen) ? chosen : ids.includes(hint ?? "") ? (hint as string) : "";
  const document = documents.find(candidate => candidate.id === component);
  if (draft.tree === null) {
    return <p id="ce-load-error" role="alert">{draft.loadError ?? "Reading the Contract…"}
      <button type="button" onClick={() => void draft.reload()}>Retry</button></p>;
  }
  const state = editState({ busy: draft.busy, pending: draft.draft.length, refusal: draft.refusal,
    savedSinceLoad: draft.applied.length > 0 });
  return <div id="contract-edit" className="ce">
    <p id="ce-state" role="status" data-state={state}>{STATE_TEXT[state]}</p>
    {draft.onDisk !== null && draft.onDisk !== draft.tree.revision ? <p id="ce-changed" role="alert">
      The Contract changed on disk (revision <code title={draft.onDisk}>{draft.onDisk.slice(0, 12)}</code>). Your pending edits are kept; a
      save from the loaded revision is refused.
      <button type="button" id="ce-reload-changed" onClick={() => void draft.reload()}>Reload</button></p> : null}
    {draft.rescan.phase !== "idle" ? <p id="ce-rescan" role="status" data-phase={draft.rescan.phase}>{draft.rescan.text}</p> : null}
    <p id="ce-revision" data-revision={draft.tree.revision} data-architecture={draft.tree.architecture_revision ?? ""}>Loaded revision <code title={draft.tree.revision}>{draft.tree.revision.slice(0, 12)}</code> · draft, not authorized.</p>
    <p className="ce-note" id="ce-authorize">Authorization is the protected Git review of the revision, outside Studio: commit the
      changed <code>.archkeel.json</code> files, open a pull request, and let a human reviewer approve and merge it.</p>
    {draft.tree.issues.length ? <ul id="ce-issues" role="alert">{draft.tree.issues.map((issue, at) =>
      <li key={at}>{JSON.stringify(issue)}</li>)}</ul> : null}
    <Choose id="ce-component" label="Component" value={component} options={ids} onChange={setChosen} />
    {document ? <section aria-label="Component">
      <ComponentFields component={component} document={document} stage={draft.stage} />
      <InterfaceEditor component={component} document={document} stage={draft.stage} enforcement={enforcement} />
      <DependencyEditor key={component} component={component} document={document} ids={ids} all={documents} stage={draft.stage} />
    </section> : <p>Choose a component.</p>}
    <section aria-label="New component"><h3>New component</h3>
      <Field id="ce-new-dir" label="Directory" value={newDirectory} onChange={setNewDirectory} />
      <Field id="ce-new-id" label="Id" value={newId} onChange={setNewId} />
      <Field id="ce-new-resp" label="Responsibilities (one per line)" value={newResponsibilities}
        onChange={setNewResponsibilities} multiline />
      <button type="button" id="ce-new-add" onClick={() => draft.stage({ op: "add_component", directory: newDirectory.trim(),
        id: newId.trim(), responsibilities: newResponsibilities.split("\n").map(line => line.trim()).filter(Boolean) })}>
        Add component</button>
    </section>
    <p id="ce-pending">{draft.draft.length} pending {draft.draft.length === 1 ? "edit" : "edits"}.
      <button type="button" id="ce-save" disabled={draft.busy || draft.draft.length === 0} onClick={() => void draft.save()}>Save</button>
      <button type="button" id="ce-reload" disabled={draft.busy} onClick={() => void draft.reload()}>Reload</button></p>
    {draft.refusal ? <p id="ce-refusal" role="alert" data-kind={draft.refusal.kind}>{draft.refusal.text}
      {draft.refusal.revision ? <> Current revision <code title={draft.refusal.revision}>{draft.refusal.revision.slice(0, 12)}</code>.</> : null}</p> : null}
  </div>;
}
