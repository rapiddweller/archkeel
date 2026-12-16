import { useMemo, useState } from "react";
import type { ContractEdit, NodeDocument } from "../model/contract-edit-model.js";
import { editState } from "../model/contract-edit-model.js";
import { Choose, Field } from "./ContractFields.js";
import { DependencyEditor, InterfaceEditor } from "./ContractStructure.js";
import type { ContractDraft } from "./useContractDraft.js";

const STATE_TEXT = {
  loaded: "Loaded. Nothing is changed.", unsaved: "Pending edits have not been saved.", saving: "Saving…",
  saved: "Saved to the working tree as a draft. Not authorized.",
  conflict: "Conflict: the Contract changed on disk. Nothing was overwritten.",
  invalid: "Refused. This edit would make the Contract invalid.", failed: "Not saved. Check Changes for earlier edits.",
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

// Stage edits against the loaded revision. The Writer checks every change on save.
export function ContractEditor({ draft, hint, enforcement }: { draft: ContractDraft; hint: string | null; enforcement: string }) {
  const documents = useMemo(() => Object.values(draft.tree?.documents ?? {}), [draft.tree]);
  const ids = documents.map(document => document.id);
  const { chosen, setChosen } = draft;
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
      <button type="button" id="ce-reload-changed" onClick={() => void draft.reload()}>{draft.draft.length ? "Review disk changes" : "Reload"}</button></p> : null}
    {draft.rescan.phase !== "idle" ? <p id="ce-rescan" role="status" data-phase={draft.rescan.phase}>{draft.rescan.text}</p> : null}
    <p id="ce-revision" data-revision={draft.tree.revision} data-architecture={draft.tree.architecture_revision ?? ""}>Loaded revision <code title={draft.tree.revision}>{draft.tree.revision.slice(0, 12)}</code> · draft, not authorized.</p>
    <p className="ce-note" id="ce-authorize">Authorization is the protected Git review of the revision, outside Studio: commit the
      changed <code>.archkeel.json</code> files, open a pull request, and let a human reviewer approve and merge it.</p>
    {draft.tree.issues.length ? <ul id="ce-issues" role="alert">{draft.tree.issues.map((issue, at) =>
      <li key={at}>{JSON.stringify(issue)}</li>)}</ul> : null}
    <Choose id="ce-component" label="Component" value={component} options={ids} onChange={setChosen} />
    {document ? <section aria-label="Component">
      <ComponentFields component={component} document={document} stage={draft.stage} />
      <InterfaceEditor component={component} document={document} all={documents} stage={draft.stage} enforcement={enforcement} />
      <DependencyEditor key={component} component={component} document={document} ids={ids} all={documents} stage={draft.stage} />
    </section> : <p>Choose a component.</p>}
    <NewComponent draft={draft} parentId={component} />
    <p id="ce-pending">{draft.draft.length} pending {draft.draft.length === 1 ? "edit" : "edits"}.
      <button type="button" id="ce-save" disabled={!draft.canSave} onClick={() => void draft.save()}>Save</button>
      <button type="button" id="ce-reload" disabled={draft.busy} onClick={() => void draft.reload()}>{draft.draft.length ? "Review disk changes" : "Reload"}</button></p>
    {draft.refusal ? <p id="ce-refusal" role="alert" data-kind={draft.refusal.kind}>{draft.refusal.text}
      {draft.refusal.revision ? <> Current revision <code title={draft.refusal.revision}>{draft.refusal.revision.slice(0, 12)}</code>.</> : null}</p> : null}
  </div>;
}

// Both entry points stage the same Writer operations. Directory edits override the suggestion.
export function NewComponent({ draft, parentId, close, onStaged }: {
  draft: ContractDraft; parentId: string; close?(): void; onStaged?(): void;
}) {
  const [name, setName] = useState("");
  const [path, setPath] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [layer, setLayer] = useState("");
  const [planned, setPlanned] = useState(false);
  const { paths, ids, layers, prefix } = useMemo(() => {
    const paths = new Set<string>();
    const ids = new Set<string>();
    const layers = new Set<string>();
    let prefix = "";
    for (const [file, node] of Object.entries(draft.tree?.documents ?? {})) {
      const end = file.lastIndexOf("/");
      if (end >= 0) {
        paths.add(file.slice(0, end));
        if (node.id === parentId) prefix = file.slice(0, end + 1);
      }
      ids.add(node.id);
      if (node.layer) layers.add(node.layer);
    }
    for (const edit of draft.draft) {
      if (edit.op !== "add_component") continue;
      paths.add(edit.directory);
      ids.add(edit.id);
    }
    return { paths, ids, layers: [...layers].sort(), prefix };
  }, [draft.tree, draft.draft, parentId]);
  const key = close ? "design-add" : "ce-new";
  const id = name.trim();
  const directory = (path ?? (id ? prefix + id : "")).trim();
  const duplicateId = id !== "" && ids.has(id);
  const duplicatePath = directory !== "" && paths.has(directory);
  const missingLayer = layer !== "" && !layers.includes(layer);
  const ready = !!id && !!directory && !duplicateId && !duplicatePath && !missingLayer && !draft.busy;
  return <form className={close ? "studio-author-popover" : "ce"} id={`${key}-component-form`} aria-label="New component"
    onSubmit={event => {
      event.preventDefault();
      if (!ready) return;
      const responsibilities = text.split("\n").map(line => line.trim()).filter(Boolean);
      draft.stage({ op: "add_component", id, directory, responsibilities });
      if (layer) draft.stage({ op: "set_layer", component: id, layer });
      if (planned) draft.stage({ op: "set_lifecycle", component: id, lifecycle: "planned" });
      setName("");
      setPath(null);
      setText("");
      setLayer("");
      setPlanned(false);
      close?.();
      onStaged?.();
    }}>
    <h3>New component</h3>
    <label className="ce-field">Component ID
      <input id={`${key}-id`} type="text" required autoFocus={!!close} placeholder="billing" value={name}
        aria-invalid={duplicateId} aria-describedby={duplicateId ? `${key}-id-error` : undefined}
        onChange={event => setName(event.currentTarget.value)} />
    </label>
    {duplicateId && <span role="alert" id={`${key}-id-error`}>Component ID “{id}” is already in use.</span>}
    <label className="ce-field">Directory from repository root
      <input id={`${key}-dir`} type="text" required value={path ?? directory} placeholder={prefix + "billing"}
        aria-invalid={duplicatePath} aria-describedby={duplicatePath ? `${key}-dir-error` : undefined}
        onChange={event => setPath(event.currentTarget.value)} />
    </label>
    {duplicatePath && <span role="alert" id={`${key}-dir-error`}>Directory “{directory}” already has a component.</span>}
    <Field id={`${key}-resp`} label="Responsibilities (one per line)" value={text} onChange={setText} multiline />
    {(layers.length > 0 || missingLayer) && <Choose id={`${key}-layer`} label="Existing layer (optional)"
      options={missingLayer ? [layer, ...layers] : layers} value={layer} onChange={setLayer} />}
    {missingLayer && <span role="alert" id={`${key}-layer-error`}>
      No component uses “{layer}” now. Clear the layer or choose another.
    </span>}
    <label className="studio-author-check">
      <input id={`${key}-planned`} type="checkbox" checked={planned} onChange={event => setPlanned(event.currentTarget.checked)} />
      Planned component
    </label>
    <div className="studio-author-actions">
      {close && <button type="button" onClick={close}>Cancel</button>}
      <button id={close ? "design-add-submit" : "ce-new-add"} type="submit" disabled={!ready}>Stage component</button>
    </div>
  </form>;
}

// The tray spans the whole draft. Only saved components belong to the navigable UML graph.
export function PendingComponents({ edits, showChanges }: { edits: readonly ContractEdit[]; showChanges(): void }) {
  const cards = useMemo(() => {
    const pending = new Map<string, { directory: string; layer?: string | null; planned?: boolean }>();
    for (const edit of edits) {
      if (edit.op === "add_component") pending.set(edit.id, { directory: edit.directory });
      if (edit.op !== "set_layer" && edit.op !== "set_lifecycle") continue;
      const card = pending.get(edit.component);
      if (!card) continue;
      pending.set(edit.component, edit.op === "set_layer"
        ? { ...card, layer: edit.layer }
        : { ...card, planned: edit.lifecycle === "planned" });
    }
    return [...pending];
  }, [edits]);
  if (!cards.length) return null;
  return <aside id="design-pending-components" aria-label="Unsaved components in this Contract" aria-live="polite">
    {cards.map(([id, card]) => <button type="button" key={id} onClick={showChanges} title="Review pending changes">
      <strong>{id}</strong> · Unsaved{card.planned ? " · planned" : ""}{card.layer && <> · Layer {card.layer}</>}
      <code>{card.directory}</code>
    </button>)}
  </aside>;
}
