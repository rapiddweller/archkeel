import { useEffect, useRef, useState } from "react";
import { fetchSource } from "../api/studio-api.js";
import { colonLabel, SOURCE_LINES, SourceExcerpt, type SourcePage } from "./SourceExcerpt.js";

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
  const section = useRef<HTMLElement>(null);
  const request = useRef(0);
  const [excerpt, setExcerpt] = useState<SourcePage | null>(null);
  const [loading, setLoading] = useState(false);
  const [requestedStart, setRequestedStart] = useState<number | undefined>();
  const [error, setError] = useState(false);
  const load = async (start?: number) => {
    const current = ++request.current;
    setRequestedStart(start);
    setLoading(true);
    setExcerpt(null);
    setError(false);
    try {
      if (!reference) throw new Error("Missing source reference.");
      const result = await fetchSource(reference, SOURCE_LINES, start);
      if (current === request.current) setExcerpt(result);
    } catch {
      if (current === request.current) setError(true);
    } finally {
      if (current === request.current) setLoading(false);
    }
  };
  useEffect(() => () => { request.current++; }, []);
  useEffect(() => {
    if (autoOpen && reference) {
      void load();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoOpen, reference]);
  useEffect(() => {
    if (autoOpen && (excerpt || error)) {
      (section.current?.querySelector(".marked") ?? section.current)?.scrollIntoView({ block: "nearest" });
    }
  }, [autoOpen, excerpt, error]);
  if (!reference) return <p className="inspector-muted">{label ? `${label}: ` : ""}Source reference is not published.</p>;
  const ariaLabel = label
    ? `Open source at ${label}`
    : path && line
      ? `Open source at ${path}:${line}`
      : "Open source";
  return <section ref={section} className={className}>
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
