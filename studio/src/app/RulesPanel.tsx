import { useRef, useState, type Ref } from "react";
import { fetchRules, type RulePage } from "../studio-api.js";

type Row = RulePage["items"][number];

// The Rules of the last verified snapshot. The panel marks them as history, and loads when it opens.
export function RulesPanel({ available, panel }: { available: boolean; panel: Ref<HTMLDetailsElement> }) {
  const [summary, setSummary] = useState("");
  const [rows, setRows] = useState<readonly Row[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<{ text: string; cursor: string } | null>(null);
  const busy = useRef(false);

  async function load(cursor = "") {
    if (busy.current) return;
    busy.current = true;
    setError(null);
    try {
      const page = await fetchRules(cursor);
      setSummary(`Historical: ${page.verdict.label} · ${page.freshness}${page.verdict.reason ? ` · ${page.verdict.reason}` : ""}`);
      setRows(previous => cursor ? [...previous, ...page.items] : page.items);
      setNext(page.next_cursor);
    } catch (reason) {
      setError({ text: reason instanceof Error ? reason.message : "The Rules request failed.", cursor });
    } finally {
      busy.current = false;
    }
  }

  return <details id="rule-verdicts" ref={panel} hidden={!available} onToggle={event => {
    if (event.currentTarget.open && available) void load();
  }}>
    <summary>Rules</summary>
    <div className="rule-panel">
      <p id="rule-summary" role="status">{summary}</p>
      <ul id="rule-rows">{rows.map(row => <li key={row.rule}>
        {row.rule}: {row.label}{row.reason ? ` · ${row.reason}` : ""}
      </li>)}</ul>
      <div id="rule-more">
        {error ? <><p role="alert">{error.text}</p>
          <button type="button" onClick={() => void load(error.cursor)}>Retry</button></>
          : next ? <button type="button" onClick={() => void load(next)}>More rules</button> : null}
      </div>
    </div>
  </details>;
}
