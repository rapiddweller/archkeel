import { useEffect, useState } from "react";
import { fetchSource } from "../api/studio-api.js";
import { colonLabel, SOURCE_LINES, SourceExcerpt, type SourcePage } from "./SourceExcerpt.js";

async function locationReference(path: string, line: number): Promise<string> {
  const payload = `[${JSON.stringify(path)}, ${line}]`;
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(payload));
  return Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, "0")).join("");
}

export function Source({
  reference,
  path,
  line,
  label,
  className = "source",
  autoOpen = false,
}: {
  reference?: string | null;
  path?: string;
  line?: number;
  label?: string;
  className?: string;
  autoOpen?: boolean;
}) {
  const [excerpt, setExcerpt] = useState<SourcePage | null>(null);
  const [loading, setLoading] = useState(false);
  const [requestedStart, setRequestedStart] = useState<number | undefined>();
  const [error, setError] = useState(false);
  const load = async (start?: number) => {
    setRequestedStart(start);
    setLoading(true);
    setError(false);
    try {
      const resolved = reference || (path && line ? await locationReference(path, line) : "");
      if (!resolved) throw new Error("Missing source reference.");
      setExcerpt(await fetchSource(resolved, SOURCE_LINES, start));
    } catch {
      setError(true);
    } finally {
      setLoading(false);
    }
  };
  useEffect(() => {
    if (autoOpen && (reference || (path && line))) {
      void load();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoOpen, reference, path, line]);
  const ariaLabel = label
    ? `Open source at ${label}`
    : path && line
      ? `Open source at ${path}:${line}`
      : "Open source";
  return <section className={className}>
    {!excerpt && !error && !label && <p className="inspector-muted">Not loaded</p>}
    {(!excerpt || label) && (
      <button type="button" className="inspector-source-trigger" disabled={loading} aria-label={ariaLabel}
        onClick={() => void load()}>
        {label ?? (path && line ? `${path}:${line}` : "Open source")}
      </button>
    )}
    {loading && <p role="status">Loading…</p>}
    {error && (
      <p role="alert">
        Unknown: Could not load source.{" "}
        <button type="button" onClick={() => void load(requestedStart)}>Retry</button>
      </p>
    )}
    {excerpt && <SourceExcerpt excerpt={excerpt} label={colonLabel} busy={loading} onPage={start => void load(start)} />}
  </section>;
}
