import { useEffect, useState } from "react";
import { fetchRules, type RulePage } from "../studio-api.js";

type Row = RulePage["items"][number];

// The Rules of the last verified snapshot. The panel marks them as history, and loads when it opens.
export function RulesPanel({ available, open, onToggle }: {
  available: boolean; open: boolean; onToggle(open: boolean): void;
}) {
  const [summary, setSummary] = useState("");
  const [rows, setRows] = useState<readonly Row[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<{ text: string; cursor: string } | null>(null);
  // The page to read. A new request replaces the one in flight, and the effect drops the old reply.
  const [request, setRequest] = useState<{ cursor: string } | null>(null);

  useEffect(() => {
    if (open && available) setRequest({ cursor: "" });
  }, [open, available]);

  useEffect(() => {
    if (!request) return;
    let active = true;
    const { cursor } = request;
    setError(null);
    fetchRules(cursor).then(page => {
      if (!active) return;
      setSummary(`Historical: ${page.verdict.label} · ${page.freshness}${page.verdict.reason ? ` · ${page.verdict.reason}` : ""}`);
      setRows(previous => cursor ? [...previous, ...page.items] : page.items);
      setNext(page.next_cursor);
    }, (reason: unknown) => {
      if (active) setError({ text: reason instanceof Error ? reason.message : "The Rules request failed.", cursor });
    });
    return () => { active = false; };
  }, [request]);

  return <details id="rule-verdicts" hidden={!available} open={open} onToggle={event => onToggle(event.currentTarget.open)}>
    <summary>Rules</summary>
    <div className="rule-panel">
      <p id="rule-summary" role="status">{summary}</p>
      <ul id="rule-rows">{rows.map(row => <li key={row.rule}>
        {row.rule}: {row.label}{row.reason ? ` · ${row.reason}` : ""}
      </li>)}</ul>
      <div id="rule-more">
        {error ? <><p role="alert">{error.text}</p>
          <button type="button" onClick={() => setRequest({ cursor: error.cursor })}>Retry</button></>
          : next ? <button type="button" onClick={() => setRequest({ cursor: next })}>More rules</button> : null}
      </div>
    </div>
  </details>;
}
