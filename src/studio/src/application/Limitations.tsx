import { useEffect, useRef, useState } from "react";
import { fetchLimitations, type Limitation } from "../api/studio-api.js";

// What the producers could not state. It is evidence of reach: no row here is a finding or a verdict.
export function Limitations({ snapshot }: { snapshot: string }) {
  const [rows, setRows] = useState<readonly Limitation[]>([]);
  const [total, setTotal] = useState(0);
  const [recorded, setRecorded] = useState(true);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  // A response counts only for the snapshot and the request that asked for it: a cursor of an older
  // snapshot or a second click on one cursor must never change the list.
  const generation = useRef(0);
  const load = (cursor?: string) => {
    const mine = ++generation.current;
    setBusy(true);
    return fetchLimitations(cursor, snapshot).then(
      page => {
        if (mine !== generation.current) return;
        if (!page.frame) {
          setError("This snapshot has no scan frame.");
          setBusy(false);
          return;
        }
        setRows(held => cursor ? [...held, ...page.items] : page.items);
        setTotal(page.total); setRecorded(page.recorded); setNext(page.next_cursor); setBusy(false);
      },
      (failure: unknown) => {
        if (mine !== generation.current) return;
        setError(failure instanceof Error ? failure.message : "Request failed."); setBusy(false);
      },
    );
  };
  useEffect(() => {
    setError(undefined); setRows([]); setTotal(0); setNext(null);
    void load();
    return () => { generation.current++; };
  }, [snapshot]);  // eslint-disable-line react-hooks/exhaustive-deps
  if (error) return <p role="status">Limitations unavailable. {error}</p>;
  const notice = recorded ? null : <p role="status">
    Not every collector records limitations for this snapshot. An empty list is not a proof that none exist.</p>;
  if (total === 0) return notice;
  return <section aria-label="Limitations">
    {notice}
    <h3>Limitations ({rows.length} of {total})</h3>
    <p>What the collectors could not state. They hold no rule and change no verdict.</p>
    <ul>{rows.map(row => <li key={row.index}>
      <strong>{row.producer}</strong> · {row.cause}{row.code ? ` · ${row.code}` : ""} · {row.reason}{row.reason_truncated ? " … (the reason is cut)" : ""}
      {row.file && <> · <code>{row.file}{row.line ? `:${row.line}` : ""}</code></>}
    </li>)}</ul>
    {next !== null && <button type="button" disabled={busy} onClick={() => void load(next)}>Show more</button>}
  </section>;
}
