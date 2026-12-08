import { useMemo, useState } from "react";
import {
  operationInput, parseNamedTypes, type ContractEdit, type NodeDocument,
} from "../model/contract-edit-model.js";
import type { ContractDraft } from "./useContractDraft.js";

function Field({ id, label, value, onChange, multiline }: {
  id: string; label: string; value: string; onChange(next: string): void; multiline?: boolean;
}) {
  return <label className="ce-field">{label}
    {multiline ? <textarea id={id} rows={2} value={value} onChange={event => onChange(event.currentTarget.value)} />
      : <input id={id} type="text" value={value} onChange={event => onChange(event.currentTarget.value)} />}
  </label>;
}

function Choose({ id, label, value, options, onChange }: {
  id: string; label: string; value: string; options: readonly string[]; onChange(next: string): void;
}) {
  return <label className="ce-field">{label}
    <select id={id} value={value} onChange={event => onChange(event.currentTarget.value)}>
      <option value="">choose…</option>{options.map(name => <option key={name} value={name}>{name}</option>)}
    </select>
  </label>;
}

// Each form stages ONE typed edit. The Writer is the only judge: no field is checked here.
export function ContractEditor({ draft, hint }: { draft: ContractDraft; hint: string | null }) {
  const documents = useMemo(() => Object.values(draft.tree?.documents ?? {}), [draft.tree]);
  const ids = documents.map(document => document.id);
  const [chosen, setChosen] = useState("");
  const component = ids.includes(chosen) ? chosen : ids.includes(hint ?? "") ? (hint as string) : "";
  const document: NodeDocument | undefined = documents.find(candidate => candidate.id === component);
  const [text, setText] = useState("");
  const [newDirectory, setNewDirectory] = useState("");
  const [newId, setNewId] = useState("");
  const [newResponsibilities, setNewResponsibilities] = useState("");
  const [face, setFace] = useState("");
  const [newFace, setNewFace] = useState("");
  const [name, setName] = useState("");
  const [binding, setBinding] = useState("");
  const [parameters, setParameters] = useState("");
  const [returns, setReturns] = useState("");
  const [typeKind, setTypeKind] = useState<"opaque" | "record">("opaque");
  const [typeName, setTypeName] = useState("");
  const [typeFields, setTypeFields] = useState("");
  const [provider, setProvider] = useState("");
  const [rationale, setRationale] = useState("");
  const [through, setThrough] = useState<readonly string[]>([]);
  const interfaces = document?.provides ?? [];
  const providerOperations = documents.find(candidate => candidate.id === provider)?.provides
    ?.flatMap(face => face.operations.map(operation => `${face.id}.${operation.name}`)) ?? [];
  const staged = (edit: ContractEdit) => draft.stage(edit);

  if (draft.tree === null) {
    return <p id="ce-load-error" role="alert">{draft.loadError ?? "Reading the Contract…"}
      <button type="button" onClick={() => void draft.reload()}>Retry</button></p>;
  }
  return <div id="contract-edit" className="ce">
    <p id="ce-revision">Loaded revision <code>{draft.tree.revision.slice(0, 12)}</code> · draft intent only: authorization is the
      protected Git review of the revision.</p>
    <Choose id="ce-component" label="Component" value={component} options={ids} onChange={setChosen} />
    {document ? <section aria-label="Component">
      <h3>Responsibilities</h3>
      <ul id="ce-responsibilities">{(document.responsibilities ?? []).map(entry => <li key={entry}>{entry}{" "}
        <button type="button" onClick={() => staged({ op: "remove_responsibility", component, text: entry })}>Remove</button></li>)}</ul>
      <Field id="ce-resp-text" label="New responsibility" value={text} onChange={setText} />
      <button type="button" id="ce-resp-add" onClick={() => { staged({ op: "add_responsibility", component, text }); setText(""); }}>
        Add responsibility</button>
      <p className="ce-note">Forbidden responsibilities, layer and lifecycle are shown and cannot be edited: the Writer has no edit for them.</p>
      <ul id="ce-fixed"><li>Forbidden: {(document.forbidden_responsibilities ?? []).join("; ") || "none"}</li>
        <li>Layer: {document.layer ?? "none"}</li><li>Lifecycle: {document.lifecycle ?? "none"}</li></ul>

      <h3>Interfaces</h3>
      <Choose id="ce-if-select" label="Interface" value={face} options={interfaces.map(entry => entry.id)} onChange={setFace} />
      <Field id="ce-if-id" label="New interface id (to add an interface)" value={newFace} onChange={setNewFace} />
      <Field id="ce-op-name" label="Operation name" value={name} onChange={setName} />
      <Field id="ce-op-binding" label="Binding (module:item, optional)" value={binding} onChange={setBinding} />
      <Field id="ce-op-params" label="Parameters (name: Type per line)" value={parameters} onChange={setParameters} multiline />
      <Field id="ce-op-returns" label="Returns (a type)" value={returns} onChange={setReturns} />
      <button type="button" id="ce-op-add" disabled={!interfaces.some(entry => entry.id === face)} onClick={() =>
        staged({ op: "add_operation", component, interface: face, operation: operationInput(name, binding, parameters, returns) })}>
        Add operation to the interface</button>{" "}
      <button type="button" id="ce-if-add" onClick={() => staged({
        op: "add_interface", component, id: newFace.trim(), operation: operationInput(name, binding, parameters, returns) })}>
        Add new interface with this operation</button>
      <ul id="ce-interfaces">{interfaces.map(entry => <li key={entry.id}>{entry.id}: {entry.operations.map(operation => operation.name).join(", ")}</li>)}</ul>

      <h3>Data types</h3>
      <Choose id="ce-type-kind" label="Kind" value={typeKind} options={["opaque", "record"]}
        onChange={next => setTypeKind(next === "record" ? "record" : "opaque")} />
      <Field id="ce-type-name" label="Type name" value={typeName} onChange={setTypeName} />
      {typeKind === "record" ? <Field id="ce-type-fields" label="Fields (name: Type per line)" value={typeFields}
        onChange={setTypeFields} multiline /> : null}
      <button type="button" id="ce-type-add" onClick={() => staged({ op: "add_type", component, data_type: typeKind === "record"
        ? { kind: "record", name: typeName.trim(), fields: parseNamedTypes(typeFields) } : { kind: "opaque", name: typeName.trim() } })}>
        Add data type</button>

      <h3>Dependencies</h3>
      <ul id="ce-requires">{(document.requires ?? []).map(need => <li key={need.component}>
        {need.component}: {(need.through ?? []).join(", ") || "types only"}</li>)}</ul>
      <Choose id="ce-grant-provider" label="Provider" value={provider} options={ids.filter(id => id !== component)}
        onChange={next => { setProvider(next); setThrough([]); }} />
      <label className="ce-field">Operations used
        <select id="ce-grant-through" multiple value={[...through]}
          onChange={event => setThrough([...event.currentTarget.selectedOptions].map(option => option.value))}>
          {providerOperations.map(operation => <option key={operation} value={operation}>{operation}</option>)}</select></label>
      <Field id="ce-grant-rationale" label="Rationale" value={rationale} onChange={setRationale} />
      <button type="button" id="ce-grant-add" onClick={() =>
        staged({ op: "add_grant", component, grant: { component: provider, rationale, through } })}>Add dependency</button>
    </section> : <p>Choose a component.</p>}

    <section aria-label="New component"><h3>New component</h3>
      <Field id="ce-new-dir" label="Directory" value={newDirectory} onChange={setNewDirectory} />
      <Field id="ce-new-id" label="Id" value={newId} onChange={setNewId} />
      <Field id="ce-new-resp" label="Responsibilities (one per line)" value={newResponsibilities}
        onChange={setNewResponsibilities} multiline />
      <button type="button" id="ce-new-add" onClick={() => staged({ op: "add_component", directory: newDirectory.trim(),
        id: newId.trim(), responsibilities: newResponsibilities.split("\n").map(line => line.trim()).filter(Boolean) })}>
        Add component</button>
    </section>
    <p id="ce-pending">{draft.draft.length} pending {draft.draft.length === 1 ? "edit" : "edits"}.
      <button type="button" id="ce-save" disabled={draft.busy || draft.draft.length === 0} onClick={() => void draft.save()}>Save</button>
      <button type="button" id="ce-reload" disabled={draft.busy} onClick={() => void draft.reload()}>Reload</button></p>
    {draft.refusal ? <p id="ce-refusal" role="alert" data-kind={draft.refusal.kind}>{draft.refusal.text}
      {draft.refusal.revision ? <> Current revision <code>{draft.refusal.revision.slice(0, 12)}</code>.</> : null}</p> : null}
  </div>;
}
