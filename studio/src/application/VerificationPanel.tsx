import { useEffect, useMemo, useState } from "react";
import { fetchPreviousVerification, fetchSearch, fetchVerification } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import {
  selectFindings, shownStatus, type Verification, type VerificationPage, type VerdictWord,
} from "../model/verification-model.js";
import { canOpenScope } from "../workspace/workspace-state.js";

const WORDS: readonly VerdictWord[] = ["PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL"];
const label = (word: VerdictWord) => word.replace("_", " ");
const KIND_TEXT = {
  current: "Current verification: the snapshot matches the tree now.",
  historical: "Historical snapshot: it is not proven to match the tree now. Run validate again.",
  discovery: "Discovery: structure was measured and no verdict was given.",
} as const;

// A component name is a button only when the snapshot has one element of that name: no id is guessed.
function Target({ name, element, onGo }: { name: string; element: string | null; onGo(id: string): void }) {
  return element ? <button type="button" onClick={() => onGo(element)}>{name}</button> : <span>{name}</span>;
}

// Which section a verdict filter keeps: a finding is a proven violation (FAIL); a gap or an undecided rule is UNKNOWN;
// a premise belongs to a rule that passed under it.
const SECTIONS = {
  findings: ["FAIL"], unknown: ["UNKNOWN"], gaps: ["UNKNOWN"], premises: ["PASS", "CONDITIONAL_PASS"],
} as const;

type Rows = Pick<Verification, "findings" | "gaps" | "unknown" | "premises" | "rules">;
const NONE: Rows = { findings: [], gaps: [], unknown: [], premises: [], rules: [] };

// The published verification of the stored snapshot. The view reads it and decides nothing: counts, rows and words
// are the ones of the core. `onResult` gives the first page to the diagram, which marks the proven violations.
export function VerificationPanel({ available, loadedRevision, rescanning, onResult, onSelect, onOpen, onDependency }: {
  // The revision of the Contract on disk, and whether the scan of a saved edit runs: the result is then historical.
  loadedRevision: string | null; rescanning: boolean;
  available: boolean; onResult(page: VerificationPage | null): void;
  onSelect(item: StudioItem): void; onOpen(item: StudioItem): void;
  // Select the drawn dependency between two snapshot elements; false when this scope does not draw it.
  onDependency(source: string, target: string): boolean;
}) {
  const [open, setOpen] = useState(false);
  const [head, setHead] = useState<VerificationPage | null>(null);
  const [rows, setRows] = useState<Rows>(NONE);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [request, setRequest] = useState<{ cursor: string } | null>(null);
  const [verdict, setVerdict] = useState<VerdictWord | "">("");
  const [rule, setRule] = useState("");
  const [component, setComponent] = useState("");
  const [lookup, setLookup] = useState<string | null>(null);
  const [previous, setPrevious] = useState<VerificationPage | null>(null);
  // The run before this one stays inspectable as history only when the server reports a previous run.
  useEffect(() => {
    if (!available || !head?.has_previous) {
      setPrevious(null);
      return;
    }
    let active = true;
    void fetchPreviousVerification().then(page => { if (active) setPrevious(page); }, () => { if (active) setPrevious(null); });
    return () => { active = false; };
  }, [available, head]);

  // The diagram needs the result without the panel being open.
  useEffect(() => { if (available) setRequest({ cursor: "" }); }, [available]);

  useEffect(() => {
    if (!request) return;
    let active = true;
    const { cursor } = request;
    setError(null);
    fetchVerification(cursor || undefined).then(page => {
      if (!active) return;
      if (!cursor) { setHead(page); onResult(page); }
      const more = page.verification;
      setRows(previous => ({
        findings: [...(cursor ? previous.findings : []), ...(more?.findings ?? [])],
        gaps: [...(cursor ? previous.gaps : []), ...(more?.gaps ?? [])],
        unknown: [...(cursor ? previous.unknown : []), ...(more?.unknown ?? [])],
        premises: [...(cursor ? previous.premises : []), ...(more?.premises ?? [])],
        rules: [...(cursor ? previous.rules : []), ...(more?.rules ?? [])],
      }));
      setNext(page.next_cursor);
    }, (reason: unknown) => {
      if (active) setError(reason instanceof Error ? reason.message : "The verification request failed.");
    });
    return () => { active = false; };
  }, [request, onResult]);

  const shown = (section: keyof typeof SECTIONS) => verdict === "" || (SECTIONS[section] as readonly string[]).includes(verdict);
  const findings = useMemo(() => shown("findings")
    ? selectFindings(rows.findings, { rule: rule || undefined, component: component || undefined }) : [],
  // eslint-disable-next-line react-hooks/exhaustive-deps
  [rows.findings, verdict, rule, component]);
  const rules = useMemo(() => [...new Set([
    ...rows.rules.map(row => row.id), ...rows.findings.map(row => row.rule), ...rows.unknown.map(row => row.rule),
    ...rows.gaps.flatMap(row => row.rule === null ? [] : [row.rule]), ...rows.premises.map(row => row.rule),
  ])].sort(), [rows]);
  const components = useMemo(() => [...new Set(rows.findings.flatMap(row =>
    [row.source_component, row.target_component].flatMap(id => id === null ? [] : [id])))].sort(), [rows.findings]);

  function go(id: string, scope: boolean) {
    setLookup(null);
    void fetchSearch({ id, limit: 1 }).then(page => {
      const [item] = page.items;
      if (!item) setLookup(`${id} is not in this snapshot.`);
      else if (scope && canOpenScope(item)) onOpen(item);
      else onSelect(item);
    }, () => setLookup(`${id} could not be looked up.`));
  }

  const verification = head?.verification ?? null;
  // The revision that this run evaluated, as its own frame names it (`revision.contract_revision`). No revision is calculated here. A result of an older
  // revision, or one that waits for the scan of a saved edit, is historical at once: nothing is evaluated here.
  const evaluated = verification?.revision.contract_revision ?? null;
  const outdated = rescanning || (loadedRevision !== null && evaluated !== null && loadedRevision !== evaluated);
  const unknownIdentity = head !== null && head.kind !== "discovery" && (!head.identity_known || !evaluated);
  const shownKind = head && (outdated || unknownIdentity) && head.kind === "current" ? "historical" : head?.kind ?? "discovery";
  const status = head ? shownStatus(head) : null;
  return <details id="verification" hidden={!available} open={open} onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>Verification</summary>
    <div className="verification-panel">
      {head ? <p id="verification-kind" role="status" data-kind={shownKind}>{KIND_TEXT[shownKind]}</p> : null}
      {head && verification ? <p id="verification-draft" data-revision={evaluated ?? ""}>
        {unknownIdentity ? <>Identity unknown (older snapshot): the revision that this run evaluated is not recorded. </> : null}
        Draft verification of revision <code title={evaluated ?? ""}>{evaluated ?? "not established"}</code>: not authorized.
        {" "}Authorization: not established by ArchKeel (it is the Git review).
        {head.run_at ? ` Run at ${new Date(head.run_at * 1000).toLocaleString()}.` : ""}</p> : null}
      {previous && previous.verification ? <section id="verification-previous" aria-label="Previous run">
        <h3>Previous run (historical){previous.identity_known ? "" : " · identity unknown (older snapshot)"}</h3>
        <p data-status={previous.verification.status} data-revision={previous.verification.revision.contract_revision ?? ""}>
          {label(previous.verification.status)} · revision <code>{previous.verification.revision.contract_revision ?? "not established"}</code>
          {previous.verification.revision.git_head ? ` · commit ${previous.verification.revision.git_head.slice(0, 8)}` : ""}
          {previous.run_at ? ` · ${new Date(previous.run_at * 1000).toLocaleString()}` : ""}
          {` · ${previous.verification.findings_count} proven violations`}</p>
        <ul id="verification-previous-findings">{previous.verification.findings.slice(0, 10).map((row, at) =>
          <li key={row.id ?? at}>{row.rule}: {row.source}{row.target ? ` → ${row.target}` : ""}{" "}
            {row.locations.map(place => `${place.path}:${place.line}`).join(", ")}</li>)}</ul>
        <p>Current run: {status ? label(status) : "none"} · revision <code>{evaluated ?? "not established"}</code></p>
      </section> : null}
      {head && verification && status ? <>
        <p id="verification-status" data-status={status}>
          <strong>{label(status)}</strong> · scope {verification.scope}
          {verification.revision.git_head ? ` · commit ${verification.revision.git_head.slice(0, 8)}${verification.revision.dirty ? " (dirty)" : ""}` : ""}
        </p>
        <ul id="verification-counts" aria-label="Rules by verdict">
          {WORDS.map(word => <li key={word} data-verdict={word}>{label(word)}: {verification.counts[word]}</li>)}
        </ul>
        <p>{verification.findings_count} proven violations · {verification.gaps_count} coverage or contract gaps</p>
        <div className="verification-filters" role="group" aria-label="Filter">
          <label>Verdict <select id="verification-verdict" value={verdict}
            onChange={event => setVerdict(event.currentTarget.value as VerdictWord | "")}>
            <option value="">all</option>{WORDS.map(word => <option key={word} value={word}>{label(word)}</option>)}
          </select></label>
          <label>Rule <select id="verification-rule" value={rule} onChange={event => setRule(event.currentTarget.value)}>
            <option value="">all</option>{rules.map(id => <option key={id} value={id}>{id}</option>)}
          </select></label>
          <label>Component <select id="verification-component" value={component}
            onChange={event => setComponent(event.currentTarget.value)}>
            <option value="">all</option>{components.map(id => <option key={id} value={id}>{id}</option>)}
          </select></label>
        </div>
        {lookup ? <p role="alert">{lookup}</p> : null}
        <section aria-label="Rules">
          <h3>Rules and their verdicts</h3>
          <ul id="verification-rules">{rows.rules.filter(row =>
            (verdict === "" || row.status === verdict) && (!rule || row.id === rule)).map(row =>
            <li key={row.id} data-rule={row.id} data-verdict={row.status}>
              <details><summary>{row.id}: {label(row.status)}</summary>
                <p>Rule type: {row.kind}</p>
                <p>Rationale: {row.rationale ?? "none published for this rule"}</p>
                {rows.unknown.filter(entry => entry.rule === row.id).map(entry =>
                  <p key={entry.rule} data-missing={row.id}>Missing evidence: {entry.why ?? "not decided"}{entry.missing ? ` · ${entry.missing}` : ""}</p>)}
                {rows.premises.filter(premise => premise.rule === row.id).map(premise =>
                  <p key={`${premise.subject}:${premise.premise_id ?? ""}`} data-premise={premise.premise_id ?? ""}>
                    Premise {premise.premise_id ?? "(none)"}: {premise.kind} · {premise.subject}
                    {premise.approved_by ? ` · approved by ${premise.approved_by}` : ""}</p>)}
              </details></li>)}</ul>
        </section>
        <section aria-label="Findings" hidden={!shown("findings")}>
          <h3>Proven violations</h3>
          {findings.length === 0 ? <p>None in the rows loaded.</p> : <ul id="verification-findings">{findings.map(row =>
            <li key={row.id ?? `${row.rule}:${row.source}:${row.target}`} data-rule={row.rule}>
              <details><summary>{row.rule}: {row.cause}</summary>
                <p>Evidence {row.evidence.length ? row.evidence.join(", ") : "none listed"}</p>
                <p>Rationale: {head?.rationales[row.rule] ?? "none published for this rule"}</p>
                <p>Action: {row.guidance ?? "none published for this finding"}</p>
                {row.from_declared_reach ? <p>Reached through a declared reach.</p> : null}
              </details>
              {row.source_component ? <Target name={row.source_component} element={row.source_element} onGo={id => go(id, true)} /> : null}
              {row.target_component ? <> → <Target name={row.target_component} element={row.target_element} onGo={id => go(id, true)} /></> : null}
              {row.source_element && row.target_element ? <button type="button"
                onClick={() => setLookup(onDependency(row.source_element!, row.target_element!)
                  ? null : "This dependency is not drawn in the scope that is open.")}>Dependency</button> : null}
              {row.source_module_element
                ? <button type="button" onClick={() => go(row.source_module_element!, false)}>Source {row.source}</button>
                : <span>Source {row.source}</span>}
              {row.locations.map(place => <small key={`${place.path}:${place.line}`}> {place.path}:{place.line}</small>)}
            </li>)}</ul>}
        </section>
        <section aria-label="Gaps" hidden={!shown("gaps")}>
          <h3>Gaps: unmeasured, never a dependency</h3>
          <ul id="verification-gaps">{rows.gaps.filter(row => !rule || row.rule === rule).map(row =>
            <li key={row.id}>{row.rule ? `${row.rule}: ` : ""}{row.reason}{row.action ? ` · Action: ${row.action}` : ""}
              {row.rule && head?.rationales[row.rule] ? ` · Rationale: ${head.rationales[row.rule]}` : ""}</li>)}</ul>
        </section>
        <section aria-label="Undecided rules" hidden={!shown("unknown")}>
          <h3>Undecided rules</h3>
          <ul id="verification-unknown">{rows.unknown.filter(row => !rule || row.rule === rule).map(row =>
            <li key={row.rule}>{row.rule}: {row.why ?? "not decided"}{row.missing ? ` · ${row.missing}` : ""}</li>)}</ul>
        </section>
        <section aria-label="Premises" hidden={!shown("premises")}>
          <h3>Conditional premises</h3>
          <ul id="verification-premises">{rows.premises.filter(row => !rule || row.rule === rule).map(row =>
            <li key={`${row.rule}:${row.subject}:${row.premise_id ?? ""}`}>{row.rule}: {row.kind} · {row.subject}
              {row.approved_by ? ` · approved by ${row.approved_by}` : ""}</li>)}</ul>
        </section>
      </> : head ? <p id="verification-none">No verdict: this snapshot is a Discovery.</p> : null}
      {error ? <><p role="alert">{error}</p>
        <button type="button" onClick={() => setRequest({ cursor: "" })}>Retry</button></> : null}
      {next ? <button type="button" id="verification-more" onClick={() => setRequest({ cursor: next })}>More rows</button> : null}
    </div>
  </details>;
}
