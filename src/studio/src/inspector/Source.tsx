import { useEffect, useMemo, useRef, useState } from "react";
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
  pageAction?(args: {snapshot: string; reference: string; start: number; limit: number}): React.ReactNode;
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
  snapshot, language, pageAction,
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
    {excerpt && pageAction?.({ snapshot, reference, start: excerpt.start, limit: SOURCE_LINES })}
    {excerpt && <SourceExcerpt excerpt={excerpt} language={language} label={colonLabel} busy={loading} onPage={start => void load(start)} />}
  </section>;
}

type ProviderScope = { snapshot: string; revision: string; provider: string };
type Review = Awaited<ReturnType<typeof fetchReview>>;

function matchesProvider(reply: Review, scope: ProviderScope) {
  return reply.verification_evidence_present && reply.snapshot === scope.snapshot &&
    reply.evaluated_contract_revision === scope.revision && reply.provider === scope.provider &&
    !reply.consumer && !reply.component;
}

// Both views read the same provider page. Never present a consumer subset as a provider total.
export function useOperationEvidence(scope: ProviderScope | null, reply: Review | null, loading: boolean) {
  const page = reply && scope && matchesProvider(reply, scope) ? reply : null;
  const rows = useMemo(() => {
    const index = new Map<string, InterfaceImplementation | null>();
    for (const row of page?.interface_implementations ?? []) {
      if (row.provider !== page?.provider) continue;
      const key = row.interface + "." + row.operation;
      index.set(key, index.has(key) ? null : row);
    }
    return index;
  }, [page]);
  if (!scope) return null;
  return {
    status(name: string, operation: string) {
      if (loading) return <small role="status">Loading…</small>;
      const result = rows.get(name + "." + operation);
      const defined = result?.definition_evidence === "observed" && !!result.definition_id;
      const label = defined ? "Defined" : result?.source_evidence === "binding_reference" ? "Binding" : "Unknown";
      return <span className="operation-status" data-defined={defined}>
        <span title="Definition in the snapshot">{label}</span>
        {result && result.covered_sites > 0 && <span title="Granted access sites">{result.covered_sites} {result.covered_sites === 1 ? "site" : "sites"}</span>}
        {result && result.violation_sites > 0 && <strong title="Access sites with findings">! {result.violation_sites}</strong>}
      </span>;
    },
    detail(provider: string, name: string, operation: string) {
      if (loading) return <small role="status">Loading…</small>;
      if (provider.replace(/^component:/, "") !== scope.provider) return null;
      const key = name + "." + operation;
      const row = rows.get(key);
      return row === undefined
        ? <LookupOperation key={scope.snapshot + ":" + scope.revision + ":" + provider + ":" + key}
            scope={scope} operation={key} />
        : <Implementation row={row} snapshot={scope.snapshot} />;
    },
  };
}

// The bounded provider reply can omit rows. Request just the selected operation then.
function LookupOperation({ scope, operation }: { scope: ProviderScope; operation: string }) {
  const [result, setResult] = useState<"idle" | "loading" | InterfaceImplementation | null>("idle");
  async function lookup() {
    setResult("loading");
    try {
      const reply = await fetchReview({ provider: scope.provider, interface_operation: operation });
      const rows = reply.interface_implementations;
      const row = rows?.length === 1 ? rows[0] : null;
      setResult(matchesProvider(reply, scope) && reply.interface_operation_status === "matched" &&
        row?.provider === scope.provider && row.interface + "." + row.operation === operation ? row : null);
    } catch {
      setResult(null);
    }
  }
  if (result === "idle") return <button type="button" onClick={() => void lookup()}>Check implementation</button>;
  if (result === "loading") return <p role="status">Loading implementation evidence…</p>;
  return <Implementation row={result} snapshot={scope.snapshot} />;
}

function Implementation({ row, snapshot }: { row: InterfaceImplementation | null; snapshot: string }) {
  if (!row) return <p role="status">Implementation evidence: UNKNOWN.</p>;
  const defined = row.definition_evidence === "observed" && row.definition_id;
  const bound = row.source_evidence === "binding_reference";
  return <div className="inspector-evidence">
    <p>Implementation: {defined ? "observed definition" : "UNKNOWN"}.</p>
    {row.covered_sites > 0 && <p>Granted access sites: {row.covered_sites}</p>}
    {row.violation_sites > 0 && <p className="operation-violation">Access sites with findings: {row.violation_sites}</p>}
    {bound && <p>Source shows the binding only.</p>}
    {((defined && row.source_evidence === "reference_published") || bound) && row.source_reference
      ? <Source key={row.source_reference} reference={row.source_reference} snapshot={snapshot} /> : null}
  </div>;
}
