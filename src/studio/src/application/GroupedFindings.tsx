import { CopyMcp, sourceAction } from "./CopyMcp.js";
import { useEffect, useState } from "react";
import { fetchCanonicalFindings, fetchFindingDetail, fetchGroupedFindings } from "../api/studio-api.js";
import { decodeFindingDetail } from "../api/studio-api-review.js";
import type { CanonicalFindingsPage, GroupedFindingRow, GroupedFindingsPage, ReviewFinding } from "../model/review-model.js";
import type { Workspace } from "../workspace/contracts.js";
import { Source } from "../inspector/index.js";

interface Scope {
  snapshot: string;
  rule: string;
  component: string;
  onActivateFinding: Workspace["selectRelationship"];
}

type Page = GroupedFindingsPage | CanonicalFindingsPage;

// Each list owns its cursor. Keep accepted pages visible while the next page loads or retries.
function usePages<P extends Page>(snapshot: string, fetchPage: (cursor?: string) => Promise<P>, expected?: number) {
  const [page, setPage] = useState<P | null>(null);
  const [request, setRequest] = useState<{ cursor?: string } | { error: string } | null>({});
  const loading = request && !("error" in request);
  const error = request && "error" in request ? request.error : null;
  useEffect(() => {
    if (!request || "error" in request) return;
    let active = true;
    const { cursor } = request;
    void fetchPage(cursor).then(next => {
      if (!active) return;
      if (next.snapshot !== snapshot) throw new Error("Findings snapshot changed. Refresh Studio.");
      const items = [...(page?.items ?? []), ...next.items];
      const total = expected ?? page?.total;
      if ((total !== undefined && next.total !== total) || items.length > next.total ||
          (next.next_cursor && (!next.items.length || next.next_cursor === cursor))) {
        throw new Error("Inconsistent findings page. Refresh Studio.");
      }
      setPage({ ...next, items });
      setRequest(null);
    }).catch((reason: unknown) => {
      if (!active) return;
      setRequest({ error: reason instanceof Error ? reason.message : "Could not load findings." });
    });
    return () => { active = false; };
  }, [request, snapshot]);

  const noun = expected === undefined ? "groups" : "findings";
  const partial = page && (page.truncated || page.items.length < page.total);
  const controls = <>
    {page && <span>{page.items.length} of {page.total} {noun} loaded</span>}
    {loading && <span role="status"> Loading {noun}…</span>}
    {error && <p role="alert">{error}</p>}
    {partial && !page.next_cursor && <p role="alert">Partial result. No continuation available.</p>}
    {!loading && (error || page?.next_cursor) && <button type="button" data-more={noun} onClick={() => {
      setRequest({ cursor: page?.next_cursor ?? undefined });
    }}>{error ? "Retry" : "Load more"} {noun}</button>}
  </>;
  return { page, controls };
}

export function GroupedFindings({
  open, available, snapshot, ...scope
}: Omit<Scope, "snapshot"> & { open: boolean; available: boolean; snapshot: string | null }) {
  const [byBinding, setByBinding] = useState(false);
  return open && available && snapshot ? <>
    <label><input type="checkbox" checked={byBinding} onChange={event => setByBinding(event.target.checked)} />
      Split by observed binding</label>
    <Groups {...scope} snapshot={snapshot} grouping={byBinding ? "pair_binding" : "pair_cause"}
      key={JSON.stringify([snapshot, scope.rule, scope.component, byBinding])} />
  </> : null;
}

function Groups({ grouping, ...scope }: Scope & { grouping: GroupedFindingsPage["group_by"] }) {
  const { snapshot, rule, component } = scope;
  const args = { snapshot, rule: rule || undefined, component: component || undefined, group_by: grouping, limit: 25 };
  const { page, controls } = usePages(snapshot, cursor => fetchGroupedFindings({ ...args, cursor }));
  return <section aria-label="Grouped findings by pair and cause" className="verification-grouped">
    <h3>Grouped findings (pair · cause{grouping === "pair_binding" && " · binding"}){page && ` — ${page.total_findings.toLocaleString()} total`}</h3>
    <CopyMcp name="findings" args={args} />
    {page?.total === 0 && !page.truncated && <p>No grouped findings for this filter.</p>}
    <ul id="verification-grouped-findings">
      {page?.items.map(row => <Group key={JSON.stringify([row.consumer, row.provider, row.cause, row.observed_binding])}
        row={row} {...scope} />)}
    </ul>
    {controls}
  </section>;
}

function Group({ row, ...scope }: Scope & { row: GroupedFindingRow }) {
  const [expanded, setExpanded] = useState(false);
  const { consumer, provider, cause } = row;
  const pair = `${consumer || "(unresolved)"} → ${provider || "(unresolved)"}`;
  const caption = <><strong>{pair}</strong> · {cause} ({row.count.toLocaleString()})
    {row.observed_binding !== undefined && <><br /><code>{row.observed_binding === null
      ? "No binding recorded" : row.observed_binding || "Empty binding"}</code></>}</>;
  return <li className="verification-grouped-row" data-consumer={consumer ?? ""}
    data-provider={provider ?? ""} data-cause={cause}>
    <div className="verification-grouped-head">
      {consumer && provider ? <button type="button" className="verification-pair-btn"
        aria-label={`Inspect ${pair}: ${cause}${row.observed_binding ? ` · ${row.observed_binding}` : ""} (${row.count} findings)`}
        onClick={() => scope.onActivateFinding({ consumer, provider })}>
        {caption}
      </button> : <span>{caption}</span>}
      <span className="verification-origin">{row.rule_ids.join(", ")}</span>
      <button type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        {expanded ? "Hide findings" : `Show findings (${row.count})`}
      </button>
    </div>
    {expanded && <Details row={row} {...scope} />}
  </li>;
}

function Details({ row, snapshot, rule, component, onActivateFinding }: Scope & { row: GroupedFindingRow }) {
  const args = {
    snapshot,
    match: row.observed_binding === undefined ? "pair_cause" : "pair_binding",
    observed_binding: row.observed_binding ?? undefined, rule: rule || undefined, component: component || undefined,
    consumer: row.consumer ?? undefined, provider: row.provider ?? undefined, cause: row.cause, limit: 25,
  } as const;
  const { page, controls } = usePages(snapshot, cursor => fetchCanonicalFindings({ ...args, cursor }), row.count);
  return <>
    <CopyMcp name="findings" args={args} />
    <ul className="verification-canonical-list">
      {page?.items.map((finding, idx) => (
        <li key={finding.finding_row ?? finding.id ?? `${finding.rule}:${idx}`} className="verification-canonical-item">
          <button type="button"
            aria-label={`Inspect finding ${finding.id ?? finding.rule}`}
            onClick={() => onActivateFinding({ snapshot: page.snapshot, finding })}>
            <code>{finding.id ?? finding.rule}</code> · {finding.observed_binding ?? finding.source}
          </button>
          {finding.target && finding.target !== finding.observed_binding && <div>{finding.target}</div>}
          {finding.contract_declaration && <div>Contract: <code>{finding.contract_declaration}</code></div>}
          {finding.guidance && <div>Suggested action: {finding.guidance}</div>}
          {finding.detail_row && <FindingDetail snapshot={snapshot} row={finding} />}
          {finding.locations.map((loc, locIdx) => (
            <Source pageAction={sourceAction} snapshot={snapshot} key={`${loc.path}:${loc.line}:${locIdx}`}
              reference={finding.source_references?.[locIdx]} path={loc.path} line={loc.line}
              label={`${loc.path}:${loc.line}`} />
          ))}
        </li>
      ))}
    </ul>
    {controls}
  </>;
}

function FindingDetail({ snapshot, row }: { snapshot: string; row: ReviewFinding }) {
  const [text, setText] = useState("");
  const [cursor, setCursor] = useState<string | undefined>();
  const [total, setTotal] = useState<number | null>(null);
  const [complete, setComplete] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [detail, setDetail] = useState<ReviewFinding | null>(null);
  const load = async () => {
    if (!row.detail_row) return;
    setLoading(true);
    setError(null);
    try {
      const page = await fetchFindingDetail(snapshot, row.detail_row, cursor);
      if (page.offset !== text.length || (total !== null && total !== page.total) ||
          (!page.next_cursor && page.offset + page.text.length !== page.total) ||
          (page.next_cursor !== null && (!page.text || page.next_cursor === cursor))) {
        throw new Error("Inconsistent finding detail. Refresh Studio.");
      }
      const next = text + page.text;
      if (!page.next_cursor) {
        const found = decodeFindingDetail(JSON.parse(next));
        if (found.id !== row.id || found.rule !== row.rule) throw new Error("Finding detail changed.");
        setDetail(found);
      }
      setText(next);
      setTotal(page.total);
      setCursor(page.next_cursor ?? undefined);
      setComplete(page.next_cursor === null);
    } catch (reason: unknown) {
      setError(reason instanceof Error ? reason.message : "Could not load finding detail.");
    } finally {
      setLoading(false);
    }
  };
  return <div>
    <p>Finding detail is paged. {total !== null && `${text.length} of ${total} characters loaded.`}</p>
    {error && <p role="alert">{error}</p>}
    {!complete && <button type="button" disabled={loading} onClick={() => void load()}>
      {loading ? "Loading detail…" : error ? "Retry detail" : "Load finding detail"}
    </button>}
    {complete && detail && <details><summary>Complete finding evidence and source references</summary>
      {detail.locations.map((loc, i) => <Source pageAction={sourceAction} snapshot={snapshot}
        key={`${loc.path}:${loc.line}:${i}`} reference={detail.source_references?.[i]}
        path={loc.path} line={loc.line} label={`${loc.path}:${loc.line}`} />)}
      <pre>{text}</pre>
    </details>}
  </div>;
}
