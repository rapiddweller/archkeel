import { useEffect, useRef, useState } from "react";
import { fetchReview, fetchSource } from "../api/studio-api.js";
import type { InterfaceImplementation } from "../model/review-model.js";
import { colonLabel, SOURCE_LINES, SourceExcerpt, type SourcePage } from "./SourceExcerpt.js";

interface SourceProps {
  reference?: string | null;
  path?: string;
  line?: number;
  label?: string;
  className?: string;
  autoOpen?: boolean;
  snapshot: string | null | undefined;
  language?: string | null;
}

export function Source(props: SourceProps) {
  if (!props.snapshot) return <p className="inspector-muted">Unknown: source snapshot is not published.</p>;
  return <BoundSource key={JSON.stringify([props.snapshot, props.reference])} {...props} snapshot={props.snapshot} />;
}

function BoundSource({
  reference,
  path,
  line,
  label,
  className = "source",
  autoOpen = false,
  snapshot, language,
}: SourceProps & { snapshot: string }) {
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
      const result = await fetchSource(reference, SOURCE_LINES, start, snapshot);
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
    {excerpt && <SourceExcerpt excerpt={excerpt} language={language} label={colonLabel} busy={loading} onPage={start => void load(start)} />}
  </section>;
}

// Query only the chosen declaration; the snapshot remains the authority for identity and source.
export function OperationEvidence({ snapshot, revision, provider, interfaceName, operation }: {
  snapshot: string; revision: string | null; provider: string; interfaceName: string; operation: string;
}) {
  const [requested, setRequested] = useState(false);
  const [result, setResult] = useState<InterfaceImplementation | null>(null);
  const [status, setStatus] = useState("idle");
  useEffect(() => {
    setRequested(false); setResult(null); setStatus("idle");
  }, [snapshot, revision, provider, interfaceName, operation]);
  useEffect(() => {
    if (!requested) return;
    let active = true;
    setStatus("loading");
    const id = provider.replace(/^component:/, "");
    void fetchReview({ provider: id, interface_operation: `${interfaceName}.${operation}` }).then(reply => {
      if (!active) return;
      const rows = reply.interface_implementations;
      const row = rows?.length === 1 ? rows[0] : null;
      if (reply.snapshot !== snapshot || !revision || reply.evaluated_contract_revision !== revision ||
          reply.interface_operation_status !== "matched" || !row || row.provider !== id ||
          row.interface !== interfaceName || row.operation !== operation) {
        setStatus("unknown"); return;
      }
      setResult(row); setStatus("ready");
    }, () => { if (active) setStatus("unknown"); });
    return () => { active = false; };
  }, [requested, snapshot, revision, provider, interfaceName, operation]);
  if (!requested) return <button type="button" onClick={() => setRequested(true)}>Check implementation</button>;
  if (status === "loading" || status === "idle") return <p role="status">Loading implementation evidence…</p>;
  if (status !== "ready" || !result) return <p role="status">Implementation evidence: UNKNOWN.</p>;
  return <div className="inspector-evidence">
    <p>Implementation: {result.definition_evidence === "observed" && result.definition_id ? "observed definition" : "UNKNOWN"}.</p>
    {result.definition_evidence === "observed" && result.definition_id && result.source_evidence === "reference_published" && result.source_reference
      ? <Source key={result.source_reference} reference={result.source_reference} snapshot={snapshot} /> : <p>Source evidence: UNKNOWN.</p>}
  </div>;
}
