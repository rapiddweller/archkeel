import { useEffect, useState } from "react";
import { fetchCanonicalFindings, fetchGroupedFindings } from "../api/studio-api.js";
import type { GroupedFindingRow, ReviewFinding, ReviewLocation } from "../model/review-model.js";
import { Source } from "../inspector/index.js";

function groupKey(row: GroupedFindingRow): string {
  return `${row.consumer ?? ""}->${row.provider ?? ""}:${row.cause}`;
}

export function GroupedFindings({
  open,
  available,
  snapshot,
  rule,
  component,
  onActivateFinding,
}: {
  open: boolean;
  available: boolean;
  snapshot: string | null;
  rule: string;
  component: string;
  onActivateFinding(input: {
    consumer: string | null;
    provider: string | null;
    sourceElement?: string | null;
    targetElement?: string | null;
    location?: ReviewLocation | null;
  }): void;
}) {
  const [groups, setGroups] = useState<readonly GroupedFindingRow[]>([]);
  const [totalFindings, setTotalFindings] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Record<string, {
    loading: boolean;
    error: string | null;
    items: readonly ReviewFinding[];
  }>>({});

  useEffect(() => {
    if (!open || !available || !snapshot) return;
    let active = true;
    setExpanded({});
    setLoading(true);
    setError(null);
    void fetchGroupedFindings({
      rule: rule || undefined,
      component: component || undefined,
      limit: 25,
    }).then(
      page => {
        if (!active) return;
        if (page.snapshot !== snapshot) { setError("Grouped findings snapshot changed."); setLoading(false); return; }
        setGroups(page.items);
        setTotalFindings(page.total_findings);
        setLoading(false);
      },
      (err: unknown) => {
        if (!active) return;
        setError(err instanceof Error ? err.message : "Could not load grouped findings.");
        setLoading(false);
      },
    );
    return () => { active = false; };
  }, [open, available, snapshot, rule, component]);

  function toggleGroup(row: GroupedFindingRow) {
    const key = groupKey(row);
    if (expanded[key]?.items.length) {
      setExpanded(prev => {
        const next = { ...prev };
        delete next[key];
        return next;
      });
      return;
    }
    setExpanded(prev => ({ ...prev, [key]: { loading: true, error: null, items: [] } }));
    void fetchCanonicalFindings({
      rule: rule || (row.rule_ids.length === 1 ? row.rule_ids[0] : undefined),
      consumer: row.consumer ?? undefined,
      provider: row.provider ?? undefined,
      cause: row.cause,
      limit: 25,
    }).then(
      page => {
        setExpanded(prev => ({ ...prev, [key]: page.snapshot === snapshot
          ? { loading: false, error: null, items: page.items }
          : { loading: false, error: "Finding snapshot changed.", items: [] } }));
      },
      (err: unknown) => {
        setExpanded(prev => ({
          ...prev,
          [key]: { loading: false, error: err instanceof Error ? err.message : "Failed to expand group.", items: [] },
        }));
      },
    );
  }

  if (!available) return null;
  return <section aria-label="Grouped findings by pair and cause" className="verification-grouped">
    <h3>Grouped findings (pair · cause){totalFindings > 0 ? ` — ${totalFindings.toLocaleString()} total` : ""}</h3>
    {loading ? <p role="status">Loading grouped findings…</p> : null}
    {error ? <p role="alert">{error}</p> : null}
    {!loading && !error && groups.length === 0 ? <p>No grouped findings for this filter.</p> : null}
    {groups.length > 0 ? (
      <ul id="verification-grouped-findings">
        {groups.map(row => {
          const key = groupKey(row);
          const detail = expanded[key];
          const pairLabel = `${row.consumer ?? "(unresolved)"} → ${row.provider ?? "(unresolved)"}`;
          return (
            <li key={key} className="verification-grouped-row" data-consumer={row.consumer ?? ""}
              data-provider={row.provider ?? ""} data-cause={row.cause}>
              <div className="verification-grouped-head">
                <button type="button" className="verification-pair-btn"
                  aria-label={`Inspect ${pairLabel}: ${row.cause} (${row.count} findings)`}
                  onClick={() => onActivateFinding({ consumer: row.consumer, provider: row.provider })}>
                  <strong>{pairLabel}</strong> · {row.cause} ({row.count.toLocaleString()})
                </button>
                <span className="verification-origin">{row.rule_ids.join(", ")}</span>
                <button type="button" aria-expanded={Boolean(detail)}
                  onClick={() => toggleGroup(row)}>
                  {detail ? "Hide findings" : `Show findings (${row.count})`}
                </button>
              </div>
              {detail?.loading ? <p role="status">Loading canonical findings…</p> : null}
              {detail?.error ? <p role="alert">{detail.error}</p> : null}
              {detail && !detail.loading && detail.items.length > 0 ? (
                <ul className="verification-canonical-list">
                  {detail.items.map((finding, idx) => (
                    <li key={finding.id ?? `${finding.rule}:${idx}`} className="verification-canonical-item">
                      <button type="button"
                        aria-label={`Highlight finding ${finding.id ?? finding.rule} in diagram`}
                        onClick={() => onActivateFinding({
                          consumer: finding.source_component,
                          provider: finding.target_component,
                          sourceElement: finding.source_element,
                          targetElement: finding.target_element,
                          location: finding.locations[0] ?? null,
                        })}>
                        <code>{finding.id ?? finding.rule}</code> · {finding.observed_binding ?? finding.source}
                      </button>
                      {finding.locations.map((loc, locIdx) => (
                        <Source snapshot={snapshot ?? undefined} key={`${loc.path}:${loc.line}:${locIdx}`}
                          reference={finding.source_references?.[locIdx]} path={loc.path} line={loc.line}
                          label={`${loc.path}:${loc.line}`} />
                      ))}
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          );
        })}
      </ul>
    ) : null}
  </section>;
}
