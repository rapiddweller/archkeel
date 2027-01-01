import { useEffect, useRef, useState } from "react";
import { CallMap, type MapControls } from "./CallMap.js";
import { evidenceLabel, incomingEvidence } from "./call-groups.js";
import { fetchCallers, type CallerList, type CallerSite } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";

const POLL_MS = 750;
const MAX_LIMITATIONS = 5;
const MAP_PAGE = 250;

type View = { kind: "idle" } | { kind: "loading" } | { kind: "building" } | { kind: "error"; message: string; retry: boolean };

/** The callers of a function or method from the code index, the same source that MCP reads. */
export function Callers({ item, snapshot, onOpenRelated, map }: {
  map?: MapControls;
  item: StudioItem; snapshot: string; onOpenRelated(id: string): void;
}) {
  const [list, setList] = useState<CallerList | null>(null);
  const [view, setView] = useState<View>({ kind: "idle" });
  // The page to read. A new request replaces the one in flight.
  const [request, setRequest] = useState<{ cursor?: string; retry?: boolean; limit?: number } | null>(null);
  const section = useRef<HTMLDetailsElement>(null);
  // Show more disappears while the next page loads. The focus goes on at the first new caller.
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
        const reply = await fetchCallers(item.id, { ...request, retry }, stop.signal);
        if (stop.signal.aborted) return;
        if (reply.state === "building") {
          setView({ kind: "building" });
          timer = window.setTimeout(() => void read(false), POLL_MS);
        } else if (reply.state === "failed") setView({ kind: "error", message: `The code index failed: ${reply.error}`, retry: true });
        else {
          const previous = request.cursor ? list : null;
          const items = previous ? previous.items.concat(reply.items) : reply.items;
          if ((request.cursor && (reply.snapshot !== previous?.snapshot || reply.index !== previous.index ||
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
          setView({ kind: "error", message: cause instanceof Error ? cause.message : "Could not load the callers.", retry: false });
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
    const loaded = next.cursor ? list?.items.length ?? 0 : 0;
    setRequest(map ? { ...next, limit: loaded < MAP_PAGE ? MAP_PAGE - loaded : MAP_PAGE } : next);
  };
  useEffect(() => {
    if (!map || view.kind !== "idle") return;
    if (!request) load({});
    else if (list?.snapshot === snapshot && list.next_cursor && list.items.length < MAP_PAGE) {
      load({ cursor: list.next_cursor });
    }
  }, [!!map, request, view.kind, list, snapshot]);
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
  <details ref={section} className="inspector-callers" onToggle={event => { if (event.currentTarget.open && !request) load(); }}>
    <summary>Observed callers{list?.indexed && ` (${list.total.toLocaleString()} call ${list.total === 1 ? "site" : "sites"})`}</summary>
    {!request && <p className="inspector-muted">Open this section to read the code index. The first time can start its build.</p>}
    {view.kind === "loading" && <p role="status">Loading callers…</p>}
    {view.kind === "building" && <p role="status">Building the code index. The callers appear here when it is ready.</p>}
    {list && <CallerResult list={list} snapshot={snapshot} name={name} onOpenRelated={onOpenRelated} />}
    {view.kind === "error" && <p role="alert">{view.message}{" "}
      <button type="button" onClick={() => load({ retry: view.retry })}>Load again</button></p>}
    {list?.next_cursor && view.kind === "idle" && <button type="button"
      onClick={() => load({ cursor: list.next_cursor ?? undefined })}>Show more</button>}
  </details></>;
}

function CallerResult({ list, snapshot, name, onOpenRelated }: {
  list: CallerList; snapshot: string; name: string; onOpenRelated(id: string): void;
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
      {list.items.map(site => <Site key={site.relation} site={site} onOpenRelated={onOpenRelated} />)}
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

function Limitations({ list }: { list: CallerList }) {
  const shown = list.limitations.slice(0, MAX_LIMITATIONS);
  const more = list.limitations_total - shown.length;
  return <div role="note"><p>The call evidence is incomplete. Callers can be missing:</p>
    <ul>{shown.map(({ part, reason }, index) => <li key={index}>{part !== null && <code>{part}</code>} {reason}</li>)}
      {more > 0 && <li>{more.toLocaleString()} more reasons</li>}</ul></div>;
}

function Site({ site, onOpenRelated }: { site: CallerSite; onOpenRelated(id: string): void }) {
  return <div className="inspector-relation" tabIndex={-1} data-relation-id={site.relation}>
    {site.on_page
      ? <button type="button" onClick={() => onOpenRelated(site.caller)}>Select {site.caller_name}</button>
      : <span>{site.caller_name} <span className="inspector-muted">(not on this page)</span></span>}
    <div>{site.path}:{site.line}{site.resolution !== "resolved" && ` · ${site.resolution.replaceAll("_", " ")}`}</div>
    {site.declaration_origin && <small className="inspector-muted">Declaration link · {evidenceLabel[incomingEvidence(site)]}</small>}
    {site.detail && <div className="inspector-muted">{site.detail}</div>}
    {site.text !== null ? <pre>{site.text}{site.text_cut && " … (cut)"}</pre>
      : <div className="inspector-muted">The file changed after the index check. Its text is not shown.</div>}
  </div>;
}
