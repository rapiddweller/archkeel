import { useEffect, useRef, useState } from "react";
import { fetchCallers, type CallerList, type CallerSite } from "../api/studio-api.js";
import type { ArtifactKind, StudioCoverage, StudioItem } from "../model/studio-model.js";
import { evidenceLabel, outgoingSiteEvidence } from "./call-evidence.js";
import { CallLimitations } from "./Callers.js";
import { Relations } from "./Relations.js";

const POLL_MS = 750;

type View =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "building" }
  | { kind: "unavailable" }
  | { kind: "error"; message: string; retry: boolean };

/** Outgoing calls of a callable definition from Base + Code stores, keeping candidates distinct. */
export function OutgoingCalls({ item, snapshot, onOpenRelated, parts, complete, artifact }: {
  item: StudioItem;
  snapshot: string;
  onOpenRelated(id: string): void;
  parts: StudioCoverage["parts"];
  complete: boolean;
  artifact: ArtifactKind;
}) {
  const [list, setList] = useState<CallerList | null>(null);
  const [view, setView] = useState<View>({ kind: "idle" });
  const [request, setRequest] = useState<{ cursor?: string; retry?: boolean } | null>(null);
  const section = useRef<HTMLDetailsElement>(null);
  const listRef = useRef<CallerList | null>(null);
  listRef.current = list;
  const firstNew = useRef<number | null>(null);
  useEffect(() => {
    const index = firstNew.current;
    if (index === null || !list || list.items.length <= index) return;
    firstNew.current = null;
    if (document.activeElement === document.body) {
      section.current?.querySelectorAll<HTMLElement>(".inspector-relation")[index]?.focus();
    }
  }, [list]);
  useEffect(() => {
    if (!request) return;
    const stop = new AbortController();
    let timer = 0;
    const read = async (retry: boolean) => {
      try {
        const reply = await fetchCallers(item.id, { direction: "out", cursor: request.cursor, retry }, stop.signal);
        if (stop.signal.aborted) return;
        if (reply.state === "unavailable") {
          setList(null);
          firstNew.current = null;
          setView({ kind: "unavailable" });
        } else if (reply.state === "building") {
          setView({ kind: "building" });
          timer = window.setTimeout(() => void read(false), POLL_MS);
        } else if (reply.state === "failed") {
          setList(null);
          firstNew.current = null;
          setView({ kind: "error", message: `The code index failed: ${reply.error}`, retry: true });
        } else {
          const previous = request.cursor ? listRef.current : null;
          const items = previous ? previous.items.concat(reply.items) : reply.items;
          if ((request.cursor && (!previous || !previous.indexed || !reply.indexed ||
              reply.snapshot !== previous.snapshot || reply.index !== previous.index ||
              reply.total !== previous.total || reply.next_cursor === request.cursor)) ||
              new Set(items.map(site => site.relation)).size !== items.length ||
              (reply.next_cursor === null ? items.length !== reply.total : !reply.items.length || items.length >= reply.total)) {
            throw new Error("The outgoing call page changed or is incomplete. Load the calls again.");
          }
          setList(previous ? { ...reply, items } : reply);
          setView({ kind: "idle" });
        }
      } catch (cause) {
        if (!stop.signal.aborted) {
          setList(null);
          firstNew.current = null;
          setView({ kind: "error", message: cause instanceof Error ? cause.message : "Could not load outgoing calls.", retry: false });
        }
      }
    };
    void read(request.retry === true);
    return () => { stop.abort(); window.clearTimeout(timer); };
  }, [request, item.id]);
  const load = (next: { cursor?: string; retry?: boolean } = {}) => {
    if (!next.cursor) setList(null);
    firstNew.current = next.cursor && list ? list.items.length : null;
    setView({ kind: "loading" });
    setRequest(next);
  };
  if (view.kind === "unavailable") {
    return <>
      <p className="inspector-muted" role="status">Code index unavailable in this view. Showing scan relations only.</p>
      <Relations item={item} kind="call" direction="out" title="Observed calls"
        onOpenRelated={onOpenRelated} parts={parts} complete={complete} artifact={artifact}
        snapshot={snapshot} initiallyOpened />
    </>;
  }
  const scanCallCoverageMissing = !item.language ||
    !parts?.some(part => part.language === item.language && part.facts?.calls != null);
  const candidateCount = list?.counts?.candidate ?? 0;
  const candidateSuffix = list?.indexed && candidateCount > 0
    ? ` · ${candidateCount.toLocaleString()} candidate`
    : "";
  return <details ref={section} className="inspector-outgoing-calls"
    onToggle={event => { if (event.currentTarget.open && !request) load(); }}>
    <summary>Observed calls{list?.indexed && ` (${list.total.toLocaleString()} call ${list.total === 1 ? "site" : "sites"}${candidateSuffix})`}</summary>
    {!request && <p className="inspector-muted">Open this section to read outgoing calls from the code index. The first time can start its build.</p>}
    {view.kind === "loading" && <p role="status">Loading outgoing calls…</p>}
    {view.kind === "building" && <p role="status">Building the code index. The outgoing calls appear here when it is ready.</p>}
    {list && <OutgoingResult list={list} snapshot={snapshot} scanCallCoverageMissing={scanCallCoverageMissing}
      onOpenRelated={onOpenRelated} />}
    {view.kind === "error" && <p role="alert">{view.message}{" "}
      <button type="button" onClick={() => load({ retry: view.retry })}>Load again</button></p>}
    {list?.next_cursor && view.kind === "idle" && <button type="button"
      onClick={() => load({ cursor: list.next_cursor ?? undefined })}>Show more</button>}
  </details>;
}

function OutgoingResult({ list, snapshot, scanCallCoverageMissing, onOpenRelated }: {
  list: CallerList;
  snapshot: string;
  scanCallCoverageMissing: boolean;
  onOpenRelated(id: string): void;
}) {
  if (list.snapshot !== snapshot) {
    return <p>Unknown: a newer scan replaced the snapshot of this page. Reload the page.</p>;
  }
  const counts = list.counts ?? { direct: 0, partial: 0, snapshot: 0, index: 0, candidate: 0, unknown: 0 };
  const declarations = counts.snapshot + counts.index;
  return <>
    <p className="inspector-muted">Checked {new Date(list.checked_at).toLocaleTimeString()} against the files on disk.</p>
    {list.changed && list.indexed && <p role="note">The project changed after the scan of this page. This list is newer than the page.
      Rescan the project to update the page.</p>}
    {!list.indexed ? <p>{list.changed ? "Unknown: this file changed or was deleted after the snapshot. Scan again."
      : "Unknown: the code index has no definition with this ID."}</p> : <>
      {list.total === 0 ? <p>No outgoing call is linked to this definition. This does not prove that no call exists.</p> : (
        <div className="inspector-call-split" role="region" aria-label="Outgoing call evidence counts">
          <p className="inspector-muted">Resolved: {counts.direct.toLocaleString()}</p>
          {counts.partial > 0 && <p className="inspector-muted">Partially resolved: {counts.partial.toLocaleString()}</p>}
          {counts.candidate > 0 && <p className="inspector-muted">Candidate (possible targets): {counts.candidate.toLocaleString()}</p>}
          {declarations > 0 && <p className="inspector-muted">Declaration links: {declarations.toLocaleString()}</p>}
          {counts.unknown > 0 && <p className="inspector-muted">Unresolved sites: {counts.unknown.toLocaleString()}</p>}
        </div>
      )}
      {list.items.map(site => <OutgoingSite key={site.relation} site={site} onOpenRelated={onOpenRelated} />)}
      {scanCallCoverageMissing && <p className="inspector-muted">Scan call coverage is not published.</p>}
      {list.gaps.length > 0 && <p className="inspector-muted">The list can be incomplete: {list.gaps.map(gap => gap.replaceAll("_", " ")).join(", ")}.</p>}
      {list.limitations_total > 0 && <CallLimitations limitations={list.limitations}
        total={list.limitations_total} subject="Outgoing calls" />}
    </>}
  </>;
}

function OutgoingSite({ site, onOpenRelated }: { site: CallerSite; onOpenRelated(id: string): void }) {
  const proof = outgoingSiteEvidence(site);
  const targetLabel = site.callee_name ?? site.callee;
  return <div className="inspector-relation" tabIndex={-1} data-relation-id={site.relation} data-proof={proof}>
    <div>
      {site.callee && targetLabel
        ? site.on_page
          ? <button type="button" onClick={() => onOpenRelated(site.callee!)}>Select {targetLabel}</button>
          : <span>{targetLabel} <span className="inspector-muted">(not on this page)</span></span>
        : <span>Unresolved target</span>}
      {" · "}<span data-evidence-label={proof}>{evidenceLabel[proof]}</span>
      {proof === "candidate" && <span className="inspector-muted"> (possible target)</span>}
    </div>
    <div>
      {site.path !== null && site.line !== null
        ? `${site.path}:${site.line}`
        : <span className="inspector-muted">This relation has no indexed source location.</span>}
      {site.expression && <>{" · "}<code className="inspector-expression">{site.expression}</code></>}
    </div>
    {site.declaration_id && site.declaration_name && (
      <>
        <button type="button" onClick={() => onOpenRelated(site.declaration_id!)}>
          Open declaration · {site.declaration_name}
        </button>
        {site.declaration_origin && (
          <small className="inspector-muted">
            {" "}Declaration link from {site.declaration_origin === "snapshot" ? "displayed scan" : "live index"}
          </small>
        )}
      </>
    )}
    {site.detail && <div className="inspector-muted">{site.detail}</div>}
    {site.path !== null && site.line !== null && (
      site.text !== null
        ? <pre>{site.text}{site.text_cut && " … (cut)"}</pre>
        : <div className="inspector-muted">The file changed after the index check. Its text is not shown.</div>
    )}
  </div>;
}
