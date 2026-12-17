import { fileLimitLabel } from "../model/verification-model.js";
import { CopyMcp, sourceAction } from "./CopyMcp.js";
import { Source } from "../inspector/index.js";
import { Hotspots } from "./Hotspots.js";
import { fetchBasis, fetchReviewQuestions, type ReviewQuestion } from "../api/studio-api.js";
import { useRulePages } from "./studio-hooks.js";
import { DependencyMatrix } from "./DependencyMatrix.js";
import { useEffect, useRef, useState } from "react";
import type { Workspace } from "../workspace/contracts.js";
import { reviewSelection, relatedRules } from "./review-questions.js";
import { GroupedFindings } from "./GroupedFindings.js";
import "./engineering-review.css";

const tabs = ["Hotspots", "Questions", "Dependencies", "Contract", "Observations"] as const;
type Tab = typeof tabs[number];

const basisLabels = new Map([
  ["rule", "Binding rule decision"],
  ["engineering hold", "Measurement hold"],
  ["engineering coverage", "Inventory coverage"],
  ["engineering observation", "Engineering observation"],
]);

interface ReviewProps {
  workspace: Workspace;
  observedOnly: boolean;
  onMap(): void;
  onSurface: Workspace["select"];
  onInterfaces(provider: string): void;
  onAtlas(): void;
  onScenarios(): void;
  onVerify(trigger: HTMLButtonElement): void;
  onInspect: Workspace["selectRelationship"];
  inspectModule(id: string, close: () => void): React.ReactNode;
}

export function EngineeringReview(props: ReviewProps) {
  const { workspace, onInspect } = props;
  const dialog = useRef<HTMLDialogElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const [tab, setTab] = useState<Tab>("Hotspots");
  const [detail, setDetail] = useState<string>();
  function chooseTab(next: Tab) {
    setDetail(undefined);
    setTab(next);
  }
  const [open, setOpen] = useState(false);
  const snapshot = workspace.response?.snapshot;
  function close() { dialog.current?.close(); setOpen(false); }
  return <>
    <button className="studio-control" id="engineering-review" ref={trigger} type="button" disabled={!snapshot}
      aria-haspopup="dialog" onClick={() => { chooseTab("Hotspots"); setOpen(true); dialog.current?.showModal(); }}>Review</button>
    <dialog ref={dialog} className="engineering-review" aria-label="Engineering review" onClose={() => setOpen(false)}>
      <header>
        <div><h2>Engineering review</h2>
          <small>{workspace.verificationSummary?.kind ?? workspace.artifact} · snapshot {snapshot?.slice(0, 8)}</small></div>
        <nav aria-label="Review tools">{tabs.map(t => <button type="button" key={t} data-review-tab={t}
          aria-pressed={tab === t} onClick={() => chooseTab(t)}>{t === "Dependencies" ? "Matrix" : t}</button>)}</nav>
        <button type="button" onClick={close} aria-label="Close engineering review">Close</button>
      </header>
      {open && snapshot && <div className="review-body" key={snapshot}>
        <div className="review-hotspot-host" hidden={tab !== "Hotspots" || !!detail}>
          <Hotspots snapshot={snapshot} hideTests={workspace.hideTests} observedOnly={props.observedOnly || workspace.artifact === "discovery"}
            surface={<SurfacePicker workspace={workspace} onSurface={props.onSurface} close={close} />}
            onRule={setDetail} inspectModule={id => props.inspectModule(id, close)}
            onAtlas={() => { close(); props.onAtlas(); }}
            onPair={(consumer, provider) => { close(); onInspect({ consumer, provider }); }} />
        </div>
        {detail && <section className="review-rule-detail">
          <button type="button" onClick={() => setDetail(undefined)}>← Back to hotspots</button>
          <h2>{detail}</h2>
          <GroupedFindings open available snapshot={snapshot} rule={detail} component=""
            onActivateFinding={input => { close(); onInspect(input); }} />
        </section>}
        {tab === "Contract" && <ContractBasis snapshot={snapshot} />}
        {tab === "Observations" && <ContractBasis snapshot={snapshot} section="engineering" />}
        {tab === "Dependencies" && <DependencyMatrix workspace={workspace}
          inspectModule={id => props.inspectModule(id, close)}
          onInterfaces={provider => { close(); props.onInterfaces(provider); }}
          onPair={(consumer, provider) => { close(); onInspect({ consumer, provider }); }} />}
        <div className="review-question-host" hidden={tab !== "Questions"}><Guide visible={tab === "Questions"} {...props} snapshot={snapshot}
          onInspect={input => { close(); onInspect(input); }}
          onVerify={() => { close(); if (trigger.current) props.onVerify(trigger.current); }}
          close={close} chooseTab={chooseTab} /></div>
      </div>}
    </dialog>
  </>;
}

function ContractBasis({ snapshot, rule, section }: { snapshot: string; rule?: string; section?: "engineering" }) {
  type Filter = { rule?: string; component?: string; declaration?: string; cursor?: string };
  const engineering = section === "engineering";
  const [history, setHistory] = useState<Filter[]>([{ rule }]);
  const filter = history[history.length - 1];
  const [result, setResult] = useState<{ filter: Filter; page: Awaited<ReturnType<typeof fetchBasis>> | string }>();
  const page = result?.filter === filter ? result.page : undefined;
  useEffect(() => {
    const request = new AbortController();
    void fetchBasis({ snapshot, section, ...filter }, request.signal).then(
      page => { if (!request.signal.aborted) setResult({ filter, page }); },
      error => { if (!request.signal.aborted) {
        setResult({ filter, page: error instanceof Error ? error.message : "Evidence unavailable." });
      } },
    );
    return () => request.abort();
  }, [snapshot, section, filter]);
  function follow(next: Filter) { setHistory(old => [...old, next]); }
  return <section className="contract-basis" aria-label={engineering ? "Engineering observations" : "Contract evidence"}>
    <form className="review-filters" key={history.length} onSubmit={event => {
      event.preventDefault();
      const fields = new FormData(event.currentTarget);
      follow({ rule: String(fields.get("rule") ?? "").trim(), component: String(fields.get("component") ?? "").trim(),
        declaration: String(fields.get("declaration") ?? "").trim() });
    }}>
      <button type="button" disabled={history.length === 1} onClick={() => setHistory(old => old.slice(0, -1))}>Back</button>
      {(engineering ? ["rule", "component"] as const : ["rule", "declaration", "component"] as const).map(key => {
        const label = engineering && key === "rule" ? "Inventory ID" : `${key} ID`;
        return <input key={key} name={key} aria-label={label} placeholder={label} defaultValue={filter[key]} />;
      })}
      <button>Find links</button>
      <CopyMcp name="engineering_review" args={{ snapshot, view: "contract", section, ...filter }} />
    </form>
    {!page ? <p role="status">Loading evidence…</p> : typeof page === "string" ? <p role="alert">{page}</p> : <>
      {engineering
        ? <p>These observations do not make contract decisions. Missing evidence does not establish absence.</p>
        : <p>Binding rule decisions apply to the selected snapshot. Missing links do not prove independence.</p>}
      <p role="status">{page.total > 0
        ? `Showing ${page.items.length} of ${page.total} published rows`
        : "No published rows for this selection"} · {page.freshness}
        {!engineering && !page.documents && " · Matching contract documents unavailable"}
        {!page.verified && " · No verification evidence"}</p>
      {page.engineeringUnavailable && <p>
        <strong>Engineering measurement unavailable:</strong> {page.engineeringUnavailable.reason}
        {page.engineeringUnavailable.gap_ids.length > 0 && <> · Related gaps: {page.engineeringUnavailable.gap_ids.join(", ")}</>}
      </p>}
      <ol>{page.items.map((row, i) => <li key={i}>
        <strong>{basisLabels.get(row.kind) ?? row.kind}</strong> {row.status}
        {row.detail_truncated && row.detail_row && <p>
          This row is incomplete. Read its full detail with MCP.
          <CopyMcp name="engineering_review" args={{ snapshot, view: "contract", section,
            ...filter, cursor: undefined, detail_row: row.detail_row }} />
        </p>}
        {row.rule && <button onClick={() => follow({ rule: row.rule ?? undefined })}>{row.rule}</button>}
        {row.declaration && <button onClick={() => follow({ declaration: row.declaration ?? undefined })}>{row.declaration}</button>}
        {row.component && <button onClick={() => follow({ component: row.component ?? undefined })}>{row.component}</button>}
        {row.subject && <> · {row.premise_kind} <code>{row.subject}</code></>}
        {row.premise && row.premise !== row.subject && <> · premise <code>{row.premise}</code></>}
        {row.window_rule && row.rule !== row.window_rule && <> · window reported by {row.window_rule}</>}
        {row.window && <> · {row.open === true ? "open" : row.open === false ? "closed" : "state unavailable"} <code>{row.window}</code></>}
        {row.accepted !== undefined && <> · {row.accepted} accepted, {row.expected} expected</>}
        {row.gap && <> · gap <code>{row.gap}</code></>}
        {row.path && <> · <code>{row.path}{row.line && `:${row.line}`}</code></>}
        {row.complete !== undefined && <> · <strong>{row.complete ? "Measurement complete" : "Measurement incomplete"}</strong></>}
        {row.effect && <> · {row.effect}</>}
        {row.files_selected !== undefined && <> · {row.files_selected} files selected, {row.files_read} read
          {row.files_unattributed ? <>, {row.files_unattributed} without one owner</> : null}
          {row.component_files !== undefined && <>, {row.component_files} in {filter.component}
            {row.component_proven === false && " (not proven complete: unowned files may belong here)"}</>}</>}
        {row.source && <> · <code>{row.source}</code>{fileLimitLabel(row)}</>}
        {row.gap_ids?.length ? <p>Related gaps: {row.gap_ids.join(", ")}</p> : null}
        {(row.fact_ids?.length || row.evidence?.length) ? <details>
          <summary>Evidence IDs</summary>
          {row.fact_ids?.length ? <p>Facts: {row.fact_ids.join(", ")}</p> : null}
          {row.evidence?.length ? <p>Source evidence: {row.evidence.join(", ")}</p> : null}
        </details> : null}
        {row.kind === "engineering coverage" && row.rule && page.rationales[row.rule] &&
          <p>Rationale: {page.rationales[row.rule]}</p>}
        {row.reason && <p>{row.reason}</p>}
        {row.kind === "hold" && row.gap && <p>{row.gap_reason ?? "Gap details unavailable in this snapshot."}</p>}
        {row.kind === "engineering observation" && row.max === undefined && !row.locations?.length && <p>No source location is published.</p>}
        {row.locations?.map((site, index) => <Source key={index} pageAction={sourceAction}
          snapshot={snapshot} reference={row.source_references?.[index]} path={site.path} line={site.line}
          label={`${site.path}:${site.line}`} />)}
      </li>)}</ol>
      {page.next && <button onClick={() => follow({ ...filter, cursor: page.next ?? undefined })}>Next page</button>}
    </>}
  </section>;
}

type GuideProps = Omit<ReviewProps, "onVerify"> & {
  snapshot: string; visible: boolean; close(): void; onVerify(): void; chooseTab(tab: Tab): void;
};

function Guide(props: GuideProps) {
  const [catalog, setCatalog] = useState<ReviewQuestion[] | string>();
  useEffect(() => {
    if (!props.visible || catalog !== undefined) return;
    let active = true;
    void fetchReviewQuestions(props.snapshot).then(
      result => { if (active) setCatalog(result); },
      reason => { if (active) setCatalog(reason instanceof Error ? reason.message : "Guide unavailable."); },
    );
    return () => { active = false; };
  }, [catalog, props.visible, props.snapshot]);
  if (typeof catalog === "string") return <p role="alert">{catalog}
    <button type="button" onClick={() => setCatalog(undefined)}>Retry</button></p>;
  return catalog ? <Questions {...props} reviewQuestions={catalog} /> : <p role="status">Loading guide…</p>;
}

function SurfacePicker({ workspace, onSurface, close }: Pick<GuideProps, "workspace" | "onSurface" | "close">) {
  const [surfaceId, setSurface] = useState("");
  const discovery = workspace.levels?.kind === "discovery" ? workspace.levels : null;
  useEffect(() => {
    if (discovery && !discovery.error) discovery.load();
  }, [discovery]);
  if (discovery && !discovery.inventory) return discovery.error
    ? <button onClick={discovery.load}>{discovery.error} Retry</button>
    : <p role="status">Loading modules…</p>;
  const surfaces = (discovery?.inventory?.items ?? workspace.response?.items ?? [])
    .filter(i => i.kind === "component" || i.kind === "module");
  const surface = surfaces.find(i => i.id === surfaceId) ?? surfaces[0];
  if (!surface) return <p>Open a scope with modules in Architecture to inspect source declarations.</p>;
  return <div className="review-surface">
    <label>In this scope <select aria-label="Observed surface" value={surface.id} onChange={e => setSurface(e.currentTarget.value)}>
      {surfaces.map(item => <option key={item.id} value={item.id}>{item.path ?? item.display_name ?? item.name}</option>)}
    </select></label>
    <button type="button" onClick={() => { close(); discovery?.focusFile(surface.id); onSurface(surface); }}>Inspect observed surface →</button>
    <small>Load surface in the inspector to see declarations. For rule violations, open Findings in a verified snapshot.</small>
  </div>;
}

function Questions({ workspace, onMap, onInterfaces, onAtlas, onScenarios, onVerify, onInspect, onSurface,
  close, snapshot, chooseTab, visible, reviewQuestions }: GuideProps & { reviewQuestions: ReviewQuestion[] }) {
  const principles = [...new Set(reviewQuestions.flatMap(q => q.principles))].sort();
  const views = [...new Set(reviewQuestions.map(q => q.view))].sort();
  const [principle, setPrinciple] = useState("");
  const [view, setView] = useState("");
  const [search, setSearch] = useState("");
  const [selected, select] = useState("Q09");
  const [ruleId, setRule] = useState("");
  const [component, setComponent] = useState("");
  const options = reviewSelection(reviewQuestions, principle, search, view);
  const question = options.find(row => row.id === selected) ?? options[0];
  const { rows, nextCursor, loadMore, error, retry, head } = workspace.verification;
  const summary = workspace.verificationSummary;
  const { expectedRules, loadingRules } = useRulePages(visible && !!question?.kinds.length, workspace.verification);
  const measured = summary?.snapshot === snapshot && head?.snapshot === snapshot;
  const rules = question && measured ? relatedRules(question, rows.rules) : [];
  const active = rules.find(r => r.id === ruleId) ?? rules.find(r => r.status === "FAIL") ?? rules[0];
  const [providerId, setProvider] = useState("");
  const providers = workspace.design.providers;
  const provider = providers.find(p => p.item.id === providerId) ?? providers[0];
  const links: Record<string, (() => void) | null> = {
    Architecture: onMap, Atlas: onAtlas, Scenarios: onScenarios,
    Interfaces: provider && measured ? () => onInterfaces(provider.item.id) : null,
    Verification: measured ? onVerify : null, Explore: onMap,
  };
  const action = question && links[question.view];
  const components = [...new Set(rows.findings.flatMap(f => [f.source_component, f.target_component])
    .filter((name): name is string => !!name))].sort();
  return <section className="review-questions">
    <div className="review-filters">
      <input type="search" aria-label="Find a review question" placeholder="Search Q01–Q24 or a topic"
        value={search} onChange={event => setSearch(event.currentTarget.value)} />
      <select aria-label="Engineering principle" value={principle} onChange={event => setPrinciple(event.currentTarget.value)}>
        <option value="">All principles</option>{principles.map(p => <option key={p}>{p}</option>)}
      </select>
      <select aria-label="Primary view" value={view} onChange={event => setView(event.currentTarget.value)}>
        <option value="">All views</option>{views.map(v => <option key={v}>{v}</option>)}
      </select>
      <span role="status">{options.length} of {reviewQuestions.length} questions</span>
      <button type="button" onClick={() => { setSearch(""); setView(""); setPrinciple(""); setRule(""); setComponent(""); }}>Reset</button>
    </div>
    <div className="review-index" aria-label="Review questions">
      {options.map(row => <button type="button" key={row.id} aria-pressed={row === question}
        onClick={() => { select(row.id); setRule(""); }}>
        <code>{row.id}</code><span>{row.title}<small>{row.view}</small></span></button>)}
      {!question && <p>No matching questions. Clear a filter.</p>}
    </div>
    {question && <section className="review-focus" key={question.id} aria-label="Question detail">
      <div className="review-kicker">{question.id} &nbsp; / &nbsp; {question.principles.join(" · ")}</div>
      <h2>{question.title}</h2><p className="review-ask">{question.ask}</p>
      <p><strong>{question.method}</strong> · Evidence needed: {question.evidence}</p>
      <details className="review-probe"><summary>Try a counterexample</summary><p>{question.probe}</p></details>
      {question.view === "Interfaces" && <>
        <SurfacePicker workspace={workspace} onSurface={onSurface} close={close} />
        {measured && provider && <label>Declared provider <select value={provider.item.id} onChange={e => setProvider(e.currentTarget.value)}>
          {providers.map(p => <option key={p.item.id} value={p.item.id}>{p.item.display_name ?? p.item.name}</option>)}
        </select></label>}
      </>}
      <div className="review-actions">
        {action ? <button type="button" className="review-primary" onClick={() => { close(); action(); }}>
          Open {question.view} →</button>
          : <span>{question.view} needs a matching verified scope{question.view === "Interfaces" ? " with a provider" : ""}.</span>}
        {question.view === "Architecture" && <button type="button" onClick={() => chooseTab("Dependencies")}>Dependency matrix</button>}
        <CopyMcp name="engineering_review" args={{snapshot, view: "catalog", question: question.id}} label="Copy MCP request" />
        {measured && action !== onVerify && <button type="button" onClick={onVerify}>Verification details</button>}
      </div>
      {question.view === "Scenarios" && <p>Open a checked story and select Transitions. Each step shows its checked
        static call, claim, missing evidence and runtime observation separately.</p>}
      <p>Paste the request into an agent connected to this ArchKeel snapshot. Ask it to investigate the question and cite source locations.</p>
      <h3>Related checks</h3>
      {error && <p role="alert">{error} <button type="button" onClick={nextCursor ? loadMore : retry}>Retry</button></p>}
      {!question.kinds.length ? <p>This question needs a human review. It has no automatic verdict.</p>
        : !measured ? !error && <p>No verified rule results available for this snapshot.</p> : <>
          <p>Each result applies to its own rule. It does not decide the entire question.</p>
          <div className="review-rules">{rules.map(rule => <button type="button" key={rule.id}
            aria-pressed={rule === active} onClick={() => setRule(rule.id)}>
            <b data-verdict={rule.status}>{rule.status.replace("_", " ")}</b> {rule.id}</button>)}</div>
          {loadingRules ? <p role="status">Loading checks · {rows.rules.length} of {expectedRules}</p>
            : !rules.length && <p>No related check in the loaded rows.</p>}
          {active && <p><strong>{active.rationale ? "Rule intent" : "Rule kind"}</strong> · {active.rationale ?? active.kind}</p>}
          {active?.status === "UNKNOWN" && <div className="review-unknown">
            Insufficient evidence to decide this rule.
            <ContractBasis key={active.id} snapshot={snapshot} rule={active.id} />
          </div>}
          {!loadingRules && !error && nextCursor && <button type="button" onClick={loadMore}>Load more verification rows</button>}
          {active?.status === "FAIL" && <>
            <label>Findings for <select value={component} aria-label="Findings component" onChange={e => setComponent(e.currentTarget.value)}>
              <option value="">All components</option>{components.map(c => <option key={c}>{c}</option>)}
            </select></label>
            {nextCursor && <small>Component choices come from loaded rows.</small>}
            <GroupedFindings open available snapshot={snapshot} rule={active.id} component={component} onActivateFinding={onInspect} />
          </>}
        </>}
    </section>}
  </section>;
}
