import { useRulePages } from "./studio-hooks.js";
import { FindingPath } from "./DependencyMatrix.js";
import { useEffect, useMemo, useRef, useState } from "react";
import { fetchComparison, fetchItem } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import { fileLimitLabel, selectFindings, shownStatus, type Verification, type VerificationFinding, type VerdictWord } from "../model/verification-model.js";
import type { VerificationState, VerificationSummary, Workspace } from "../workspace/contracts.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import { Source } from "../inspector/index.js";
import { GroupedFindings } from "./GroupedFindings.js";
import { Limitations } from "./Limitations.js";

const WORDS: readonly VerdictWord[] = ["PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL"];
const label = (word: VerdictWord) => word.replace("_", " ");
const KIND_TEXT = {
  current: "Current snapshot: the inputs match the tree now (saved snapshot; run validate to re-verify).",
  historical: "Historical snapshot: it is not proven to match the tree now. Run validate again.",
  discovery: "Discovery: structure was measured and no verdict was given.",
} as const;

// A component name is a button only when the snapshot has one element of that name: no id is guessed.
function Target({ name, element, onGo }: { name: string; element: string | null; onGo(id: string): void }) {
  return element ? <button type="button" onClick={() => onGo(element)}>{name}</button> : <span>{name}</span>;
}

const SECTIONS = {
  findings: ["FAIL"], unknown: ["UNKNOWN"], gaps: ["UNKNOWN"], premises: ["PASS", "CONDITIONAL_PASS"],
} as const;

const CHANGES = [
  ["newly_reported", "Newly reported"],
  ["persisting", "Still reported"],
  ["no_longer_reported", "No longer reported"],
] as const;

function Comparison({ snapshot, previous, before, after }: {
  snapshot: string; previous: string; before: Verification; after: Verification;
}) {
  const [result, setResult] = useState<Awaited<ReturnType<typeof fetchComparison>> | null>(null);
  useEffect(() => {
    let active = true;
    void fetchComparison(snapshot, previous).then(
      value => { if (active) setResult(value); },
      (error: unknown) => {
        if (active) setResult({ status: "not_available", reason: error instanceof Error ? error.message : "Request failed." });
      },
    );
    return () => { active = false; };
  }, [snapshot, previous]);

  if (!result) return <p role="status">Comparing saved runs…</p>;
  if (result.status === "not_available") return <p role="status">Comparison unavailable. {result.reason}</p>;
  return <section id="verification-comparison" aria-label="Changes since the previous run">
    <div className="verification-comparison-groups">
      {CHANGES.map(([key, name]) => {
        const { count, examples, truncated } = result[key];
        const title = <><strong>{count}</strong> {name}</>;
        return examples.length ? <details data-change={key} key={key}>
          <summary>{title}</summary>
          {truncated && <p>Showing {examples.length} of {count} findings.</p>}
          <ul>{examples.map(({ id, rule, source, target, location }) =>
            <li key={id}><strong>{rule}</strong> · {source}{target && ` → ${target}`}
              {location && <> · <code>{location.path}:{location.line}</code></>} · <code>{id}</code></li>)}</ul>
        </details> : <span data-change={key} key={key}>{title}{truncated && " · examples omitted"}</span>;
      })}
    </div>
    <p>{result.coverage_changed === null ? "Stream coverage unknown" :
      result.coverage_changed ? "Scope or stream coverage changed" : "Same scope and stream states"}
      {` · Gaps ${before.gaps_count} → ${after.gaps_count} · UNKNOWN rules ${before.counts.UNKNOWN} → ${after.counts.UNKNOWN}`}</p>
    <p>{result.caution}</p>
  </section>;
}

const MIN_DRAWER_HEIGHT = 96;
const MAX_DRAWER_RATIO = 0.7;

export function VerificationPanel({
  available,
  verification: state,
  summary,
  rescanning,
  open,
  onOpenChange,
  verdict,
  onVerdictChange,
  onSelect,
  onOpen,
  onActivateRelationship, gapRequest,
}: {
  summary: VerificationSummary | null; rescanning: boolean;
  available: boolean; verification: VerificationState;
  open: boolean; onOpenChange(open: boolean): void;
  verdict: VerdictWord | ""; onVerdictChange(verdict: VerdictWord | ""): void;
  onSelect(item: StudioItem): void; onOpen(item: StudioItem): void;
  onActivateRelationship: Workspace["selectRelationship"];
  gapRequest?: number;
}) {
  const { head, rows, nextCursor, previous, error, loadMore, retry } = state;
  const [rule, setRule] = useState("");
  const [component, setComponent] = useState("");
  const [lookup, setLookup] = useState<string | null>(null);
  const [panelHeight, setPanelHeight] = useState<number | null>(null);
  const [sourceFinding, setSourceFinding] = useState<VerificationFinding | null>(null);
  const [openGap, setOpenGap] = useState<string | null>(null);
  const [diagnostic, setDiagnostic] = useState<string>();
  const [allGaps, setAllGaps] = useState(false);
  const related = diagnostic ? rows.gaps.filter(row => row.diagnostic_group === diagnostic) : [];
  useEffect(() => {
    setDiagnostic(undefined);
    setAllGaps(false);
  }, [head, rule, gapRequest]);
  const panelRef = useRef<HTMLDivElement>(null);
  const gapsRef = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!gapRequest) return;
    setRule("");
    setComponent("");
    const frame = requestAnimationFrame(() => {
      gapsRef.current?.focus({ preventScroll: true });
      gapsRef.current?.scrollIntoView({ block: "start" });
    });
    return () => cancelAnimationFrame(frame);
  }, [gapRequest]);
  const resizeStart = useRef<{ pointerId: number; y: number; height: number } | null>(null);

  const shown = (section: keyof typeof SECTIONS) => verdict === "" || (SECTIONS[section] as readonly string[]).includes(verdict);
  const findings = useMemo(() => shown("findings")
    ? selectFindings(rows.findings, { rule: rule || undefined, component: component || undefined }) : [],
  // eslint-disable-next-line react-hooks/exhaustive-deps
  [rows.findings, verdict, rule, component]);
  const rules = useMemo(() => [...new Set([
    ...rows.rules.map(row => row.id), ...rows.findings.map(row => row.rule), ...rows.unknown.map(row => row.rule),
    ...rows.gaps.flatMap(row => row.affected_rules ?? (row.rule === null ? [] : [row.rule])), ...rows.premises.map(row => row.rule),
  ])].sort(), [rows]);
  const components = useMemo(() => [...new Set(rows.findings.flatMap(row =>
    [row.source_component, row.target_component].flatMap(id => id === null ? [] : [id])))].sort(), [rows.findings]);

  function maxDrawerHeight(): number {
    return typeof window !== "undefined" ? Math.max(240, Math.round(window.innerHeight * MAX_DRAWER_RATIO)) : 640;
  }

  function clampHeight(next: number): number {
    return Math.max(MIN_DRAWER_HEIGHT, Math.min(maxDrawerHeight(), Math.round(next)));
  }

  function expandForEvidence() {
    setPanelHeight(height => Math.max(height ?? 0, clampHeight(window.innerHeight * 0.45)));
  }

  function go(id: string, scope: boolean) {
    setLookup(null);
    void fetchItem(id, head?.snapshot).then(item => {
      if (!item) setLookup(`${id} is not in this snapshot.`);
      else if (scope && canOpenScope(item)) onOpen(item);
      else onSelect(item);
    }, () => setLookup(`${id} could not be looked up.`));
  }

  const verification = head?.verification ?? null;
  const missingGaps = rows.gaps.length < (verification?.gaps_count ?? 0);
  const needGaps = missingGaps && (diagnostic
    ? related.length < (related[0]?.diagnostic_total ?? 0) : allGaps);
  useRulePages(open, state, shown("gaps") && needGaps);

  const evaluated = verification?.revision.contract_revision ?? null;
  const unknownIdentity = head !== null && head.kind !== "discovery" && (!head.identity_known || !evaluated);
  const shownKind = summary?.kind ?? head?.kind ?? "discovery";
  const freshness = summary?.freshness ?? head?.freshness;
  const status = head ? shownStatus(head) : null;
  const changedInputs = head?.changed_inputs ?? [];
  const inlineChanged = changedInputs.length > 0 && changedInputs.length <= 2
    ? `changed: ${changedInputs.join(", ")}${head?.changed_inputs_cut ? " and more" : ""}`
    : null;
  const freshnessNote = head && head.freshness !== "fresh" ? [
    inlineChanged,
    head.freshness_reason ?? null,
    head.action ?? null,
  ].filter(Boolean).join(" · ") : "";

  return <details id="verification" className="verification-drawer" hidden={!available} open={open}
    onKeyDown={event => {
      if (event.key === "Escape" && open) {
        event.preventDefault();
        event.stopPropagation();
        onOpenChange(false);
      }
    }}
    onToggle={event => onOpenChange(event.currentTarget.open)}>
    <summary className="verification-drawer-summary">
      <span>Verification details</span>
      {open ? (
        <button type="button" id="verification-close" className="verification-close-btn"
          aria-label="Close verification panel"
          onClick={event => {
            event.preventDefault();
            event.stopPropagation();
            onOpenChange(false);
          }}>Close</button>
      ) : null}
    </summary>
    {open ? (
      <div className="verification-resize-handle" role="separator" aria-orientation="horizontal"
        aria-label="Resize verification panel" aria-valuemin={MIN_DRAWER_HEIGHT}
        aria-valuemax={maxDrawerHeight()} aria-valuenow={panelHeight ?? 132} tabIndex={0}
        onPointerDown={event => {
          if (!event.isPrimary || event.button !== 0) return;
          const previous = resizeStart.current;
          if (previous && event.currentTarget.hasPointerCapture(previous.pointerId)) return;
          event.preventDefault();
          event.currentTarget.setPointerCapture(event.pointerId);
          resizeStart.current = {
            pointerId: event.pointerId,
            y: event.clientY,
            height: panelHeight ?? panelRef.current?.getBoundingClientRect().height ?? 132,
          };
        }}
        onPointerMove={event => {
          const start = resizeStart.current;
          if (start?.pointerId !== event.pointerId || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
          setPanelHeight(clampHeight(start.height + start.y - event.clientY));
        }}
        onLostPointerCapture={event => {
          if (resizeStart.current?.pointerId === event.pointerId) resizeStart.current = null;
        }}
        onKeyDown={event => {
          const step = event.shiftKey ? 48 : 20;
          const current = panelHeight ?? panelRef.current?.getBoundingClientRect().height ?? 132;
          if (event.key === "ArrowUp") {
            event.preventDefault();
            setPanelHeight(clampHeight(current + step));
          } else if (event.key === "ArrowDown") {
            event.preventDefault();
            setPanelHeight(clampHeight(current - step));
          }
        }} />
    ) : null}
    <div ref={panelRef} className="verification-panel"
      style={panelHeight !== null ? { height: `${panelHeight}px` } : undefined}>
      {head ? <p id="verification-kind" role="status" data-kind={shownKind} data-freshness={freshness}>
        {KIND_TEXT[shownKind]}{freshness !== "fresh" ? ` · ${freshness}` : ""}{freshnessNote ? ` · ${freshnessNote}` : ""}
      </p> : null}
      {open && !rescanning && head?.snapshot && verification && previous?.snapshot && previous.verification ?
        <Comparison key={JSON.stringify([head.snapshot, previous.snapshot])} snapshot={head.snapshot}
          previous={previous.snapshot} before={previous.verification} after={verification} /> : null}
      {changedInputs.length > 2 ? <details className="verification-changed">
        <summary>
          {changedInputs.length} changed {changedInputs.length === 1 ? "file" : "files"} since snapshot
          {head?.changed_inputs_cut ? "+" : ""}
        </summary>
        <ul>{changedInputs.map(path => <li key={path}><code>{path}</code></li>)}</ul>
      </details> : null}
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
        {previous.verification.findings.length > 0 && <details>
          <summary>First findings of the previous run</summary>
          <ul id="verification-previous-findings">{previous.verification.findings.slice(0, 10).map((row, at) =>
          <li key={row.id ?? at}>{row.rule}: {row.source}{row.target ? ` → ${row.target}` : ""}{" "}
            {row.locations.map(place => `${place.path}:${place.line}`).join(", ")}</li>)}</ul>
        </details>}
        <p>Current run: {status ? label(status) : "none"} · revision <code>{evaluated ?? "not established"}</code></p>
      </section> : null}
      {head && verification && status ? <>
        <p id="verification-status" data-status={status}>
          <strong>{label(status)}</strong> · scope {verification.scope}
          {verification.contract_mode === "static_structure" ? " · Static boundaries only. Runtime dispatch is unverified." : ""}
          {verification.revision.git_head ? ` · commit ${verification.revision.git_head.slice(0, 8)}${verification.revision.dirty ? " (dirty)" : ""}` : ""}
        </p>
        <ul id="verification-counts" aria-label="Rules by verdict">
          {WORDS.map(word => <li key={word} data-verdict={word}>{label(word)}: {verification.counts[word]}</li>)}
        </ul>
        <p>{verification.findings_count} proven violations · {verification.gaps_count} coverage or contract gaps
          {verification.gap_breakdown ?
            ` (${verification.gap_breakdown.collection} collection + ${verification.gap_breakdown.contract} contract)` : null}
        </p>
        <section aria-label="Evidence coverage">
          <h3>Evidence coverage</h3>
          {!rows.coverage?.length ? <p>Stream coverage not published.</p> : <ul>
            {rows.coverage.map(({ part, states }, index) => <li key={index}>{part ?? "Scan"} · {states
              ? `Source ${states.source} · Windows ${states.windows} · Source calls ${states.source_calls.replace("_", " ")}`
              : "Stream coverage not published"}</li>)}
          </ul>}
          <p>Undecided access rows {verification.undecided_accesses ?? "not published"} · Distinct evidence IDs {verification.undecided_evidence_ids ?? "not published"} · Applied premises {verification.applied_premises ?? "not published"}</p>
          {verification.shared_window_gap_ids !== undefined &&
            <p>{verification.shared_window_gap_ids} IDs occur in both windows and collection gaps. Count each shared observation once.</p>}
          {rows.access_causes?.map(({ count, example, locations, source_references }, index) =>
            <details key={index} onToggle={event => {
              if (event.currentTarget.open) expandForEvidence();
            }}>
              <summary>{example.rule} · {example.reason ?? "No reason published"} · {count} undecided rows</summary>
              <p>Example · {example.source_component || "Unknown consumer"} → {example.target_component || "Unknown provider"} · {example.evidence.join(", ") || "No evidence ID published"}</p>
              {locations.length ? locations.map((place, at) => <Source key={at} snapshot={head.snapshot}
                reference={source_references?.[at]} path={place.path} line={place.line} label={`${place.path}:${place.line}`} />)
                : <p>Source location not published.</p>}
            </details>)}
        </section>
        <div className="verification-filters" role="group" aria-label="Filter">
          <label>Verdict <select id="verification-verdict" value={verdict}
            onChange={event => onVerdictChange(event.currentTarget.value as VerdictWord | "")}>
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
        {shown("findings") && verification.findings_count > 0 ? (
          <GroupedFindings open={open} available={available}
            snapshot={head?.snapshot ?? null}
            rule={rule} component={component}
            onActivateFinding={onActivateRelationship} />
        ) : null}
        <section aria-label="Rules">
          <h3>Rules and their verdicts</h3>
          <ul id="verification-rules">{rows.rules.filter(row =>
            (verdict === "" || row.status === verdict) && (!rule || row.id === rule)).map(row =>
            <li key={row.id} data-rule={row.id} data-verdict={row.status} data-origin={row.origin ?? ""}>
              <details><summary>{row.id}: {label(row.status)}{row.origin
                ? <span className="verification-origin" data-origin={row.origin}>{row.origin === "built_in" ? "built-in" : "declared"}</span>
                : null}</summary>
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
          {findings.length === 0 ? <p>None in the rows loaded.</p> : <ul id="verification-findings">{findings.map((row, rowIndex) => {
            const snapshot = head.snapshot;
            const activate = snapshot ? () => onActivateRelationship({ snapshot, finding: row }) : null;
            const findingKey = `${row.id ?? "finding"}:${rowIndex}`;
            return <li key={findingKey} data-rule={row.rule}>
              <details onToggle={event => {
                if (!event.currentTarget.open) {
                  setSourceFinding(current => current === row ? null : current);
                  return;
                }
                setSourceFinding(row);
                expandForEvidence();
                const finding = event.currentTarget;
                requestAnimationFrame(() => finding.scrollIntoView({ block: "start" }));
              }}><summary onKeyDown={event => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  event.currentTarget.click();
                }
              }}>{row.rule}: {row.cause}{fileLimitLabel(row)}</summary>
                <FindingPath finding={row} />
                <p>Evidence {row.evidence.length ? row.evidence.join(", ") : "none listed"}</p>
                <p>Rationale: {head?.rationales[row.rule] ?? "none published for this rule"}</p>
                <p>Action: {row.guidance ?? "none published for this finding"}</p>
                {row.from_declared_reach ? <p>Reached through a declared reach.</p> : null}
              </details>
              {row.source_component ? <Target name={row.source_component} element={row.source_element} onGo={id => go(id, true)} /> : null}
              {row.target_component ? <> → <Target name={row.target_component} element={row.target_element} onGo={id => go(id, true)} /></> : null}
              {activate && row.source_element && row.target_element ? <button type="button"
                aria-label={`Highlight dependency ${row.source_component ?? row.source_element} to ${row.target_component ?? row.target_element}`}
                onClick={activate}
                onKeyDown={event => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    activate();
                  }
                }}>Dependency</button> : null}
              {row.source_module_element
                ? <button type="button" onClick={() => go(row.source_module_element!, false)}>Source {row.source}</button>
                : <span>Source {row.source}</span>}
              {row.locations.length
                ? row.locations.map((place, index) => (
                  <Source snapshot={head?.snapshot} key={`${head?.snapshot}:${place.path}:${place.line}:${row.source_references?.[index] ?? ""}:${index}`} reference={row.source_references?.[index]} path={place.path} line={place.line}
                    label={`${place.path}:${place.line}`} autoOpen={sourceFinding === row && index === 0} />
                ))
                : <small> site not published</small>}
            </li>;
          })}</ul>}
        </section>
        <section ref={gapsRef} tabIndex={-1} aria-label="Gaps" hidden={!shown("gaps")}>
          <h3>Gaps: unmeasured, never a dependency</h3>
          {!diagnostic && missingGaps && nextCursor && <button onClick={() => setAllGaps(!allGaps)}>
            {allGaps ? "Pause" : "Load all gaps"} · {rows.gaps.length} of {verification.gaps_count} loaded
          </button>}
          {head?.target_holds && !rule && !component && <details>
            <summary>Unknown import targets · {rows.targetHolds?.length ?? 0} of {head.target_holds.total}</summary>
            {head.target_holds.truncated && <p>The published topology omits additional imports.</p>}
            <ol>{rows.targetHolds?.map((hold, index) => <li key={index}>
              <strong>{hold.source}</strong> · {hold.part ?? "Part unknown"} · <code>{hold.fact_id}</code>
              <p>Target UNKNOWN · {hold.evidence.length} of {hold.evidence_total} evidence records</p>
              <ul>{hold.evidence.map((site, n) => <li key={n}><code>{site.id}</code>{site.part !== hold.part && ` · ${site.part ?? "Part unknown"}`}
                {site.location?.reference && head.snapshot ? <Source snapshot={head.snapshot}
                  reference={site.location.reference} path={site.location.path} line={site.location.line}
                  label={`${site.location.path}:${site.location.line}`} />
                  : <small> · {site.location && `${site.location.path}:${site.location.line} · `}source unavailable</small>}
              </li>)}</ul>
            </li>)}</ol>
          </details>}
          {diagnostic && <p>
            {related[0]?.detail}<br />
            Same diagnostic across all rules · {related.length} of {related[0]?.diagnostic_total} gap rows loaded
            {nextCursor && needGaps && !error && " · Loading evidence… "}
            <button onClick={() => setDiagnostic(undefined)}>Clear diagnostic filter</button>
          </p>}
          <ul id="verification-gaps">{(diagnostic ? related : rows.gaps.filter(row => !rule || row.rule === rule || row.affected_rules?.includes(rule))).map(row =>
            <li key={row.id} data-gap-id={row.id}>
              <details open={openGap === row.id} onToggle={event => {
                if (event.currentTarget.open) {
                  setOpenGap(row.id);
                  expandForEvidence();
                } else setOpenGap(current => current === row.id ? null : current);
              }}>
                <summary>{row.rule ? `${row.rule}: ` : ""}{diagnostic && row.locations?.length === 1
                  ? `${row.locations[0].path}:${row.locations[0].line}` : row.reason}
                  {!!row.locations?.length && (!diagnostic || row.locations.length !== 1) && <small>
                  {row.locations.length === 1 ? ` · ${row.locations[0].path}:${row.locations[0].line}` : ` · ${row.locations.length} locations`}
                </small>}</summary>
                <p>{row.source} · {row.kind} · <code>{row.id}</code></p>
                {diagnostic && row.locations?.length === 1 ? <p>{row.reason}</p>
                  : !diagnostic && row.detail && <p>Collector diagnostic · {row.detail}</p>}
                {!diagnostic && row.diagnostic_group && <button onClick={() => {
                  setAllGaps(false);
                  setOpenGap(null);
                  setDiagnostic(row.diagnostic_group);
                  gapsRef.current?.scrollIntoView({ block: "start" });
                }}>Show {row.diagnostic_total} gaps with this diagnostic</button>}
                {row.affected_rules?.length ? <p>Linked rules · {row.affected_rules.join(", ")}</p> : null}
                {row.evidence?.length ? <p>Evidence · {row.evidence.join(", ")}</p> : null}
                {row.action && <p>Action: {row.action}</p>}
                {row.rule && head?.rationales[row.rule] && <p>Rationale: {head.rationales[row.rule]}</p>}
                {openGap === row.id && (row.locations?.length ? row.locations.map((place, index) =>
                  <Source key={`${row.id}:${index}`} snapshot={head?.snapshot} reference={row.source_references?.[index]}
                    path={place.path} line={place.line} label={`${place.path}:${place.line}`}
                    autoOpen={index === row.source_references?.findIndex(Boolean)} />)
                  : <p className="inspector-muted">Source location not published.</p>)}
              </details>
            </li>)}</ul>
        </section>
        <section aria-label="Undecided rules" hidden={!shown("unknown")}>
          <h3>Undecided rules</h3>
          <ul id="verification-unknown">{rows.unknown.filter(row => !rule || row.rule === rule).map(row =>
            <li key={row.rule}>{row.rule}: {row.why ?? "not decided"}{row.missing ? ` · ${row.missing}` : ""}</li>)}</ul>
        </section>
        {head?.snapshot ? <Limitations snapshot={head.snapshot} /> : null}
        <section aria-label="Premises" hidden={!shown("premises")}>
          <h3>Conditional premises</h3>
          <ul id="verification-premises">{rows.premises.filter(row => !rule || row.rule === rule).map(row =>
            <li key={`${row.rule}:${row.subject}:${row.premise_id ?? ""}`}>{row.rule}: {row.kind} · {row.subject}
              {row.approved_by ? ` · approved by ${row.approved_by}` : ""}</li>)}</ul>
        </section>
      </> : head ? <p id="verification-none">No verdict: this snapshot is a Discovery.</p> : null}
      {error ? <><p role="alert">{error}</p>
        <button type="button" onClick={retry}>Retry</button></> : null}
      {nextCursor ? <button type="button" id="verification-more" onClick={loadMore}>More rows</button> : null}
    </div>
  </details>;
}
