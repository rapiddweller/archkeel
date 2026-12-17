import { useEffect, useState } from "react";
import { fetchLimitations, type Limitation } from "../api/studio-api.js";

// What the producers could not state. It is evidence of reach: no row here is a finding or a verdict.
export function Limitations({ snapshot }: { snapshot: string }) {
  const [rows, setRows] = useState<readonly Limitation[]>([]);
  const [total, setTotal] = useState(0);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  // One request at a time: a second click on the same cursor would append the same page twice.
  const load = (cursor?: string) => {
    setBusy(true);
    return fetchLimitations(cursor, snapshot).then(
      page => { setRows(held => cursor ? [...held, ...page.items] : page.items); setTotal(page.total); setNext(page.next_cursor); },
      (failure: unknown) => setError(failure instanceof Error ? failure.message : "Request failed."),
    ).finally(() => setBusy(false));
  };
  useEffect(() => { setError(undefined); void load(); }, [snapshot]);  // eslint-disable-line react-hooks/exhaustive-deps
  if (error) return <p role="status">Limitations unavailable. {error}</p>;
  if (total === 0) return null;
  return <section aria-label="Limitations">
    <h3>Limitations ({rows.length} of {total})</h3>
    <p>What the collectors could not state. They hold no rule and change no verdict.</p>
    <ul>{rows.map(row => <li key={row.index}>
      <strong>{row.producer}</strong> · {row.cause}{row.code ? ` · ${row.code}` : ""} · {row.reason}{row.reason_truncated ? " … (the reason is cut)" : ""}
      {row.file && <> · <code>{row.file}{row.line ? `:${row.line}` : ""}</code></>}
    </li>)}</ul>
    {next !== null && <button type="button" disabled={busy} onClick={() => void load(next)}>Show more</button>}
  </section>;
}
