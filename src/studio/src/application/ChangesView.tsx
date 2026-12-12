import { useEffect, useRef, useState } from "react";
import { Source } from "../inspector/index.js";
import { fetchReview } from "../api/studio-api.js";
import { describeEdit, type ContractEdit } from "../model/contract-edit-model.js";
import type { ReviewResponse } from "../model/review-model.js";
import type { ContractDraft } from "./useContractDraft.js";
import "./changes.css";

type Change = NonNullable<ContractDraft["change"]>;

export function ActivityButton({ draft, open }: { draft: ContractDraft; open(): void }) {
  const clients = draft.liveRefresh && draft.activity ? draft.activity.connected : [];
  const change = draft.change;
  if (!change && !clients.length && draft.activity !== null) return null;
  return <button type="button" className="studio-control design-activity" id="design-activity"
    title={clients.length ? `Connected via MCP · ${clients.join(", ")}` : "Review design changes"} onClick={open}>
    {clients.length > 0 && <span className="design-online">MCP · {clients.length}</span>}
    {change ? <span>{change.receipt ? change.receipt.client : "External change"} · {change.available ? change.items.length || "No component changes" : "Review"}</span>
      : !clients.length && "MCP status unavailable"}
  </button>;
}

function display(value: unknown) {
  if (Array.isArray(value) && value.length && value.every(item => typeof item === "string")) return value.join("\n");
  return value === undefined ? "—" : typeof value === "string" ? value : JSON.stringify(value, null, 2);
}

function DifferenceList({ change, show }: { change: Change; show?(id: string): void }) {
  if (!change.available) return <p role="alert">Cannot match components reliably. Check the Contract issues before continuing.</p>;
  if (!change.items.length) return <p>No component document changed between these revisions.</p>;
  return <div className="design-differences">{change.items.map(item =>
    <article key={item.id} data-change={item.kind}>
      <strong>{item.kind === "added" ? "+" : item.kind === "removed" ? "−" : "Δ"} {item.id}</strong> · {item.kind}
      {show && item.to && <button type="button" onClick={() => show(`component:${item.id}`)}>Show</button>}
      <small>{item.from && item.from !== item.to ? item.from + (item.to ? " → " : "") : ""}{item.to}</small>
      {item.fields.map(field => <details key={field.name} open={!show && item.fields.length === 1}>
        <summary>{field.name.replaceAll("_", " ")}</summary>
        <div className="design-before-after">
          <div>Base<pre>{display(field.before)}</pre></div>
          <div>On disk<pre>{display(field.after)}</pre></div>
        </div>
      </details>)}
    </article>)}</div>;
}

function ReviewDialog({ draft, change }: { draft: ContractDraft; change: Change }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, []);
  return <dialog ref={dialog} onCancel={draft.dismiss} aria-labelledby="review-title" className="design-review">
    <h2 id="review-title">Review concurrent edits</h2>
    <p>Base <code>{change.before.slice(0, 12)}</code> → on disk <code>{change.after.slice(0, 12)}</code></p>
    <DifferenceList change={change} />
    <h3>Your pending edits</h3>
    <ol>{draft.draft.map((edit, index) => <li key={index}>{describeEdit(edit)}</li>)}</ol>
    {draft.refusal?.kind === "lost" && <p role="alert">{draft.refusal.text} Discard the pending edit if it is already on disk.</p>}
    {draft.checkFailed && <p role="alert">Cannot check the latest revision. Your base is unchanged.</p>}
    {draft.onDisk !== change.after && <p role="alert">A newer revision exists. Review it before continuing.</p>}
    <p>Changing the base keeps your edits pending. Save separately after review.</p>
    <footer><button type="button" onClick={draft.dismiss}>Keep original base</button>
      <button type="button" id="review-accept" disabled={draft.busy || !change.available}
        onClick={() => void draft.acceptBase()}>{draft.onDisk !== change.after ? "Review latest" : "Use disk revision"}</button></footer>
  </dialog>;
}

export function RevisionNotice({ draft, reload }: { draft: ContractDraft; reload(): Promise<void> }) {
  if (!draft.tree || !draft.onDisk || draft.onDisk === draft.tree.revision) return null;
  return <div id="studio-revision-banner" className="studio-revision-banner" role="alert">
    <span>Contract changed on disk · <code>{draft.tree.revision.slice(0, 12)}</code> → <code>{draft.onDisk.slice(0, 12)}</code>
      {draft.draft.length > 0 && ` · ${draft.draft.length} pending · original base retained`}</span>
    <button type="button" id="studio-reload-contract" disabled={draft.busy}
      onClick={() => void reload()}>{draft.draft.length ? "Review changes" : "Reload contract"}</button>
    {draft.candidate && draft.change && <ReviewDialog draft={draft} change={draft.change} />}
  </div>;
}

function editComponent(edit: ContractEdit) {
  return edit.op === "add_component" ? edit.id : edit.op === "set_layout" ? null : edit.component;
}

function Impact({ component, snapshot }: { component: string; snapshot: string }) {
  const [result, setResult] = useState<ReviewResponse | string | null>(null);
  useEffect(() => {
    let active = true;
    fetchReview({ component, limit: 12 }).then(
      review => { if (active) setResult(review); },
      error => { if (active) setResult(error instanceof Error ? error.message : "No review available."); },
    );
    return () => { active = false; };
  }, [component]);
  if (!result || typeof result === "string") return <p role="status">{result ?? "Reading evidence…"}</p>;
  if (result.snapshot !== snapshot) return <p>Snapshot changed. Reopen this review after the scan.</p>;
  if (result.missing_topology_components?.length) return <p>Component missing from the measured topology. Rescan to check it.</p>;
  if (!result.verification_evidence_present) return <p>No verification evidence in this snapshot.</p>;
  const rules = new Set(result.findings.map(row => row.rule));
  const accesses = result.observed_accesses;
  const incomplete = result.coverage?.complete !== true || result.coverage.truncated !== false;
  return <div className="design-impact">
    <p>Snapshot <code>{result.snapshot.slice(0, 10)}</code> · {result.freshness} · {result.truncated || result.next_cursor ? "partial page" : "published evidence"}.
      These sites may be affected. Rescan after saving to verify.</p>
    {incomplete && <p>Scan coverage incomplete or unknown.</p>}
    <p>Rules with findings · {[...rules].join(", ") || "none on this page"}</p>
    {result.contract_grants.map(grant => <p key={grant.id}>Declared · {grant.consumer} → {grant.provider}</p>)}
    {accesses.map(access => <div key={access.relation_id}>
      {access.source_component ?? access.source_module} → {access.target_component ?? access.target_module}
      <small>{access.binding} · {access.condition}</small>
      {access.locations.map((loc, index) => <Source key={index} reference={loc.reference} snapshot={snapshot}
        path={loc.path} line={loc.line} label={`${loc.path}:${loc.line}`} />)}
    </div>)}
    {!accesses.length && <p>No observed access on this page. This cannot prove absence.</p>}
    {result.coverage_gaps.map((gap, i) => <p key={i}>Gap · {gap.reason}</p>)}
  </div>;
}


export function ChangesView({ draft, snapshot, show }: { draft: ContractDraft; snapshot?: string; show?(id: string): void }) {
  const change = draft.change;
  const [impact, setImpact] = useState<string>();
  const components = new Set([...draft.draft.map(editComponent), ...(change?.items ?? []).map(item => item.id)]);
  components.delete(null);
  const newComponent = draft.draft.some(edit => edit.op === "add_component" && edit.id === impact) ||
    (draft.candidate && change?.items.some(item => item.kind === "added" && item.id === impact));
  return <div id="contract-changes" className="ce">
    <p>Loaded revision <code title={draft.tree?.revision}>{draft.tree?.revision.slice(0, 12) ?? "not read"}</code>.</p>
    {draft.activity && draft.liveRefresh && <p>Connected via MCP · {draft.activity.connected.join(", ") || "none"}</p>}
    {change && <section>
      <h3>{change.receipt ? change.receipt.client + " · " + change.receipt.operation.replaceAll("_", " ") : "External change"}</h3>
      <code>{change.before.slice(0, 12)} → {change.after.slice(0, 12)}</code>
      <DifferenceList change={change} show={show} />
      <button type="button" onClick={draft.dismiss}>Clear highlights</button>
    </section>}
    {components.size > 0 && <section><h3>Potential impact</h3>
      {[...components].map(id => id && <button type="button" key={id} aria-pressed={impact === id}
        onClick={() => setImpact(impact === id ? undefined : id)}>{id}</button>)}
      {impact && components.has(impact) && (!snapshot ? <p>No verification snapshot available.</p>
        : newComponent
          ? <p>New component. Save and rescan before checking its implementation.</p>
          : <Impact key={`${impact}:${snapshot}:${draft.tree?.revision}:${draft.onDisk ?? draft.tree?.revision}`} component={impact} snapshot={snapshot} />)}
    </section>}
    <h3>Pending ({draft.draft.length})</h3>
    {draft.draft.length === 0 ? <p>No pending edit.</p> : <ol id="changes-pending">{draft.draft.map((edit, index) =>
      <li key={`${index}:${describeEdit(edit)}`}>{describeEdit(edit)}{" "}
        <button type="button" disabled={draft.busy} onClick={() => draft.unstage(index)}>Discard this edit</button></li>)}</ol>}
    <p className="ce-actions">
      <button type="button" id="changes-save" disabled={!draft.canSave} onClick={() => void draft.save()}>Save</button>{" "}
      <button type="button" id="changes-discard" disabled={draft.busy || draft.draft.length === 0} onClick={draft.discard}>Discard all</button>
    </p>
    <h3>Saved in this session ({draft.applied.length})</h3>
    {draft.applied.length === 0 ? <p>Nothing saved yet.</p> : <ol id="changes-applied">{draft.applied.map(entry =>
      <li key={entry.to}>{describeEdit(entry.edit)} · <code title={entry.from}>{entry.from.slice(0, 8)}</code> → <code title={entry.to}>{entry.to.slice(0, 8)}</code> ·
        {" "}{entry.files.join(", ")}</li>)}</ol>}
    <p className="ce-note">The Writer applies each edit on the revision that it carries. Git review authorizes the design.</p>
  </div>;
}
