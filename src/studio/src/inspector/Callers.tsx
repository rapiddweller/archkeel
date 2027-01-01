import { useEffect, useRef, useState } from "react";
import { fetchCallers, type CallerList, type CallerSite } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import { CallMap, type MapControls } from "./CallMap.js";
import { evidenceLabel, incomingEvidence } from "./call-evidence.js";
import { Source } from "./Source.js";

const POLL_MS = 750;
const MAX_LIMITATIONS = 5;
const MAP_PAGE = 250;

const unavailableText = {
  missing_from_scan: "Not selectable: this caller definition is missing from the scan snapshot.",
  changed_since_scan: "Not selectable: this caller definition changed after the scan snapshot.",
  not_on_page: "Not selectable: this caller definition is not in this snapshot.",
} as const;

type View = { kind: "idle" } | { kind: "loading" } | { kind: "building" } | { kind: "error"; message: string; retry: boolean };

/** The callers of a function or method from the code index, the same source that MCP reads. */
export function Callers({
  item, snapshot, onOpenRelated, map, initialOpen = false, onOpenChange, onBeforeNavigate, onLoaded,
}: {
  item: StudioItem; snapshot: string; onOpenRelated(id: string): void; map?: MapControls;
  initialOpen?: boolean; onOpenChange?(open: boolean): void; onBeforeNavigate?(): void; onLoaded?(): void;
}) {
  const [list, setList] = useState<CallerList | null>(null);
  const [view, setView] = useState<View>(() => (initialOpen ? { kind: "loading" } : { kind: "idle" }));
  // The page to read. A new request replaces the one in flight.
  const [request, setRequest] = useState<{ cursor?: string; retry?: boolean; limit?: number } | null>(() => (initialOpen ? {} : null));
  const section = useRef<HTMLDetailsElement>(null);
  const listRef = useRef<CallerList | null>(null);
  listRef.current = list;
  const loadedOnce = useRef(false);
  // Show more disappears while the next page loads. The focus goes on at the first new caller.
  const firstNew = useRef<number | null>(null);
  useEffect(() => {
    if (list && !loadedOnce.current) {
      loadedOnce.current = true;
      onLoaded?.();
    }
    const index = firstNew.current;
    if (index === null || !list || list.items.length <= index) return;
    firstNew.current = null;
    if (document.activeElement === document.body) {
      section.current?.querySelectorAll<HTMLElement>(".inspector-relation")[index]?.focus();
    }
  }, [list, onLoaded]);
  useEffect(() => {
    if (!request) return;
    const stop = new AbortController();
    let timer = 0;
    const read = async (retry: boolean) => {
      try {
        const reply = await fetchCallers(item.id, { cursor: request.cursor, limit: request.limit, retry }, stop.signal);
        if (stop.signal.aborted) return;
        if (reply.state === "unavailable") {
          setList(null);
          firstNew.current = null;
          setView({ kind: "error", message: "The code index is unavailable.", retry: false });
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
            throw new Error("The caller page changed or is incomplete. Load the call sites again.");
          }
          setList(previous ? { ...reply, items, unlinked: previous.unlinked } : reply);
          setView({ kind: "idle" });
        }
      } catch (cause) {
        if (!stop.signal.aborted) {
          setList(null);
          firstNew.current = null;
          setView({ kind: "error", message: cause instanceof Error ? cause.message : "Could not load the callers.", retry: false });
        }
      }
    };
    void read(request.retry === true);
    return () => { stop.abort(); window.clearTimeout(timer); };
  }, [request, item.id]);
  const load = (next: { cursor?: string; retry?: boolean } = {}) => {
    if (!next.cursor) setList(null);
    const loaded = next.cursor ? listRef.current?.items.length ?? 0 : 0;
    firstNew.current = next.cursor && listRef.current ? loaded : null;
    setView({ kind: "loading" });
    setRequest(map ? { ...next, limit: loaded < MAP_PAGE ? MAP_PAGE - loaded : MAP_PAGE } : next);
  };
  const hasMap = Boolean(map);
  useEffect(() => {
    if (!hasMap || view.kind !== "idle") return;
    if (!request) load({});
    else if (list?.snapshot === snapshot && list.next_cursor && list.items.length < MAP_PAGE) {
      load({ cursor: list.next_cursor });
    }
  }, [hasMap, request, view.kind, list, snapshot]);
  function openList() {
    map?.close();
    if (section.current) {
      section.current.open = true;
      requestAnimationFrame(() => section.current?.scrollIntoView({ block: "start" }));
    }
  }
  const name = item.display_name ?? item.name;
  return <>{map && <CallMap item={item} snapshot={snapshot} list={list} view={view}
    controls={map} openList={openList} coverage={list && <Coverage list={list} name={name} />}
    reload={() => load({ retry: view.kind === "error" && view.retry })}
    more={() => load({ cursor: list?.next_cursor ?? undefined })} />}
  <details ref={section} open={initialOpen || undefined} className="inspector-callers" onToggle={event => {
    const isOpen = event.currentTarget.open;
    onOpenChange?.(isOpen);
    if (isOpen && !request) load();
  }}>
    <summary>Observed callers{list?.indexed && ` (${list.total.toLocaleString()} call ${list.total === 1 ? "site" : "sites"})`}</summary>
    {!request && <p className="inspector-muted">Open this section to read the code index. The first time can start its build.</p>}
    {view.kind === "loading" && <p role="status">Loading callers…</p>}
    {view.kind === "building" && <p role="status">Building the code index. The callers appear here when it is ready.</p>}
    {list && <CallerResult list={list} snapshot={snapshot} language={item.language} name={name}
      onOpenRelated={onOpenRelated} onBeforeNavigate={onBeforeNavigate} />}
    {view.kind === "error" && <p role="alert">{view.message}{" "}
      <button type="button" onClick={() => load({ retry: view.retry })}>Load again</button></p>}
    {list?.next_cursor && view.kind === "idle" && <button type="button"
      onClick={() => load({ cursor: list.next_cursor ?? undefined })}>Show more</button>}
  </details></>;
}

function CallerResult({ list, snapshot, language, name, onOpenRelated, onBeforeNavigate }: {
  list: CallerList; snapshot: string; language?: string | null; name: string;
  onOpenRelated(id: string): void; onBeforeNavigate?(): void;
}) {
  if (list.snapshot !== snapshot) {
    return <p>Unknown: a newer scan replaced the snapshot of this page. Reload the page.</p>;
  }
  const newer = list.changed;
  return <>
    <p className="inspector-muted">Checked {new Date(list.checked_at).toLocaleTimeString()} against the files on disk.</p>
    {newer && list.indexed && <p role="note">The project changed after the scan of this page. This list is newer than the page.
      Rescan the project to update the page.</p>}
    {!list.indexed ? <p>{newer ? "Unknown: this file changed or was deleted after the snapshot. Scan again."
      : "Unknown: the code index has no definition with this ID."}</p> : <>
      {list.total === 0 && <p>No call is linked to this definition. This does not prove that no caller exists.</p>}
      {list.items.map(site => <Site key={site.relation} site={site} snapshot={snapshot} language={language}
        onOpenRelated={onOpenRelated} onBeforeNavigate={onBeforeNavigate} />)}
      <Coverage list={list} name={name} />
    </>}
  </>;
}

function Coverage({ list, name }: { list: CallerList; name: string }) {
  return <>
    {list.gaps.length > 0 && <p className="inspector-muted">The list can be incomplete: {list.gaps.map(gap => gap.replaceAll("_", " ")).join(", ")}.</p>}
    {list.limitations_total > 0 && <Limitations list={list} />}
    {list.unlinked && (list.unlinked.total > 0 || list.unlinked.truncated) && <details>
      <summary>Possible callers: {list.unlinked.truncated && "at least "}{list.unlinked.total.toLocaleString()} written calls of “{name}” without a known target</summary>
      <ul>{list.unlinked.items.map(call => <li key={call.id}>{call.path}:{call.line}
        {call.expression && <> · <code>{call.expression}</code>{call.expression_cut && " … (cut)"}</>}
        {call.reason && <span className="inspector-muted"> · {call.reason}</span>}</li>)}</ul>
      {list.unlinked.truncated && <p className="inspector-muted">The search stopped at its limit. More possible callers can exist.</p>}
      {list.unlinked.items.length < list.unlinked.total &&
        <p className="inspector-muted">Only the first {list.unlinked.items.length} are shown.</p>}
    </details>}
  </>;
}

export function CallLimitations({ limitations, total, subject }: {
  limitations: CallerList["limitations"]; total: number; subject: string;
}) {
  const shown = limitations.slice(0, MAX_LIMITATIONS);
  const more = total - shown.length;
  return <div role="note"><p>The call evidence is incomplete. {subject} can be missing:</p>
    <ul>{shown.map(({ part, reason }, index) => <li key={index}>{part !== null && <code>{part}</code>} {reason}</li>)}
      {more > 0 && <li>{more.toLocaleString()} more reasons</li>}</ul></div>;
}

function Limitations({ list }: { list: CallerList }) {
  return <CallLimitations limitations={list.limitations} total={list.limitations_total} subject="Callers" />;
}

function Site({ site, snapshot, language, onOpenRelated, onBeforeNavigate }: {
  site: CallerSite; snapshot: string; language?: string | null;
  onOpenRelated(id: string): void; onBeforeNavigate?(): void;
}) {
  const [sourceOpen, setSourceOpen] = useState(false);
  const proof = incomingEvidence(site);
  const hasLocation = site.path !== null && site.line !== null;
  const location = hasLocation ? `${site.path}:${site.line}` : "Location unavailable";
  const canOpenSource = !site.on_page && hasLocation && site.source_state === "snapshot" &&
    site.source_reference !== undefined && site.text !== null;
  return <div className="inspector-relation" tabIndex={-1} data-relation-id={site.relation} data-proof={proof}
    data-caller-id={site.caller} data-on-page={site.on_page}>
    {site.on_page
      ? <button type="button" onClick={() => { onBeforeNavigate?.(); onOpenRelated(site.caller); }}>
          Select {site.caller_name}
        </button>
      : <span>{site.caller_name} <span className="inspector-muted">(not on this page)</span></span>}
    {!site.on_page && site.enclosing_name && (
      <div className="inspector-muted">Enclosing: {site.enclosing_name}</div>
    )}
    {!site.on_page && site.unavailable_reason && (
      <div className="inspector-muted">{unavailableText[site.unavailable_reason]}</div>
    )}
    <div>{location} · {evidenceLabel[proof]}</div>
    {site.declaration_origin && <small className="inspector-muted">Declaration link from {site.declaration_origin === "snapshot" ? "displayed scan" : "live index"}</small>}
    {site.detail && <div className="inspector-muted">{site.detail}</div>}
    {canOpenSource && (
      <button type="button" className="inspector-source-trigger" aria-expanded={sourceOpen}
        onClick={() => setSourceOpen(open => !open)}>
        {sourceOpen ? `Hide ${location}` : `Open ${location}`}
      </button>
    )}
    {site.text !== null ? <pre>{site.text}{site.text_cut && " … (cut)"}</pre>
      : <div className="inspector-muted">The file changed after the index check. Its text is not shown.</div>}
    {!site.on_page && site.text !== null && site.source_state === "file_changed" && (
      <div className="inspector-muted">The file changed after the scan snapshot. Rescan to open this source location.</div>
    )}
    {!site.on_page && site.text !== null && site.source_state === "index_only" && (
      <div className="inspector-muted">This location is only in the newer code index and not in the scanned snapshot. Rescan to open it.</div>
    )}
    {canOpenSource && sourceOpen && site.path !== null && site.line !== null && (
      <Source snapshot={snapshot} reference={site.source_reference} path={site.path} line={site.line}
        language={language} autoOpen />
    )}
  </div>;
}
