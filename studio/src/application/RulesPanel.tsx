import { useEffect, useState } from "react";
import { fetchFindings, fetchRules, type FindingPage, type RulePage } from "../api/studio-api.js";

type Row = RulePage["items"][number];

// The Rules of the last verified snapshot. The panel marks them as history, and loads when it opens.
export function RulesPanel({ snapshot, available, open, onToggle }: {
  snapshot: string | null; available: boolean; open: boolean; onToggle(open: boolean): void;
}) {
  const [summary, setSummary] = useState("");
  const [rows, setRows] = useState<readonly Row[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<{ text: string; cursor: string } | null>(null);
  // The page to read. A new request replaces the one in flight, and the effect drops the old reply.
  const [request, setRequest] = useState<{ cursor: string } | null>(null);

  useEffect(() => {
    if (open && available) setRequest({ cursor: "" });
  }, [open, available, snapshot]);

  useEffect(() => {
    if (!request) return;
    let active = true;
    const { cursor } = request;
    setError(null);
    fetchRules(cursor).then(page => {
      if (!active) return;
      // A verdict that is not fresh says why: the inputs that changed, or the reason that the scan gives.
      const why = page.freshness === "fresh" ? "" : [
        page.changed_inputs?.length
          ? `changed: ${page.changed_inputs.join(", ")}${page.changed_inputs_cut ? " and more" : ""}` : null,
        page.freshness_reason ?? null,
        page.action ?? null,
      ].filter(Boolean).join(" · ");
      setSummary(`Historical: ${page.verdict.label} · ${page.freshness}${why ? ` · ${why}` : ""}${
        page.verdict.reason ? ` · ${page.verdict.reason}` : ""}`);
      setRows(previous => cursor ? [...previous, ...page.items] : page.items);
      setNext(page.next_cursor);
    }, (reason: unknown) => {
      if (active) setError({ text: reason instanceof Error ? reason.message : "The Rules request failed.", cursor });
    });
    return () => { active = false; };
  }, [request]);

  return <details id="rule-verdicts" hidden={!available} open={open}>
    <summary onClick={event => {
      // Synchronous controlled toggle prevents async toggle events from racing map/overview re-renders.
      event.preventDefault();
      onToggle(!open);
    }}>Rules</summary>
    <div className="rule-panel">
      <p id="rule-summary" role="status">{summary}</p>
      <ul id="rule-rows">{rows.map(row => <li key={row.rule}>
        {row.rule}: {row.label}{row.reason ? ` · ${row.reason}` : ""}
        <Violations rule={row.rule} />
      </li>)}</ul>
      <div id="rule-more">
        {error ? <><p role="alert">{error.text}</p>
          <button type="button" onClick={() => setRequest({ cursor: error.cursor })}>Retry</button></>
          : next ? <button type="button" onClick={() => setRequest({ cursor: next })}>More rules</button> : null}
      </div>
    </div>
  </details>;
}

// The violations of one rule with the place of each, loaded when the list opens.
function Violations({ rule }: { rule: string }) {
  const [rows, setRows] = useState<FindingPage["items"]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState(false);
  const [request, setRequest] = useState<{ cursor?: string } | null>(null);

  useEffect(() => {
    if (!request) return;
    let active = true;
    setError(false);
    fetchFindings(rule, request.cursor).then(page => {
      if (!active) return;
      setRows(previous => request.cursor ? [...previous, ...page.items] : page.items);
      setNext(page.next_cursor);
      setLoaded(true);
    }, () => { if (active) setError(true); });
    return () => { active = false; };
  }, [rule, request]);

  return <details className="rule-violations" onToggle={event => {
    if (event.currentTarget.open && !loaded && !request) setRequest({});
  }}>
    <summary>Violations</summary>
    {error ? <p role="alert">Could not load the violations. <button type="button" onClick={() => setRequest({ cursor: next ?? undefined })}>Retry</button></p>
      : !loaded ? <p role="status">Loading…</p>
      : rows.length === 0 ? <p>No violation is recorded for this rule.</p>
      : <ul>{rows.map((row, index) => <li key={`${row.subject}:${row.at ?? ""}:${index}`}>
        {row.subject} · {row.at ?? "site not published"}
      </li>)}</ul>}
    {next && !error ? <button type="button" onClick={() => setRequest({ cursor: next })}>More violations</button> : null}
  </details>;
}
