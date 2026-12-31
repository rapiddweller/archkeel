import { useEffect, useState } from "react";
import { fetchComparison } from "../api/studio-api.js";
import type { Verification } from "../model/verification-model.js";

type Reply = Awaited<ReturnType<typeof fetchComparison>>;
type Loc = { readonly path: string; readonly line: number };

const SINGLE_GROUPS = [
  ["newly_reported", "Newly reported"],
  ["persisting", "Still reported"],
  ["no_longer_reported", "No longer reported"],
] as const;

const MATCH_GROUPS = [
  ["moved", "Moved"],
  ["id_changed", "ID changed (same location)"],
] as const;

const formatLoc = (loc: Loc | null) => loc ? `${loc.path}:${loc.line}` : "location unavailable";

function formatValue(value: unknown): string {
  return value === undefined ? "absent" : typeof value === "string" ? value : JSON.stringify(value);
}

function formatLocs(locs: readonly (Loc | null)[], first: Loc | null): string {
  if (locs.length === 0) return formatLoc(first);
  return locs.map(formatLoc).join(", ");
}

function GroupShell({ change, name, count, truncated, shown, children }: {
  change: string; name: string; count: number; truncated: boolean; shown: number;
  children: React.ReactNode;
}) {
  const title = <><strong>{count}</strong> {name}</>;
  return shown > 0 ? <details data-change={change}>
    <summary>{title}</summary>
    {truncated && <p>Showing {shown} of {count} entries.</p>}
    <ul>{children}</ul>
  </details> : <span data-change={change}>{title}{truncated && " · examples omitted"}</span>;
}

export function VerificationComparison({ snapshot, previous, before, after }: {
  snapshot: string; previous: string; before: Verification; after: Verification;
}) {
  const [result, setResult] = useState<Reply | null>(null);
  useEffect(() => {
    let active = true;
    void fetchComparison(snapshot, previous).then(
      value => { if (active) setResult(value); },
      (error: unknown) => {
        if (active) setResult({ status: "not_available", reason: error instanceof Error ? error.message : "Request failed." });
      },
    );
    return () => { active = false; };
  }, [snapshot, previous]);

  if (!result) return <p role="status">Comparing saved runs…</p>;
  if (result.status === "not_available") return <p role="status">Comparison unavailable. {result.reason}</p>;

  const flags = [
    result.coverage_changed === null ? "Stream coverage unknown"
      : result.coverage_changed ? "Scope or stream coverage changed" : "Same scope and stream states",
    result.gaps_changed ? "Gaps changed" : null,
    result.rule_holds_changed ? "Rule holds changed" : null,
    result.contract_revision_changed ? "Contract revision changed" : null,
    result.engine_changed === null ? "Engine build unknown"
      : result.engine_changed ? "Engine build changed" : null,
  ].filter(Boolean).join(" · ");

  const ambSummary = result.ambiguous_summary;
  const amb = result.ambiguous_matches;

  return <section id="verification-comparison" aria-label="Changes since the previous run">
    <div className="verification-comparison-groups">
      {SINGLE_GROUPS.map(([key, name]) => {
        const group = result[key];
        return <GroupShell key={key} change={key} name={name} count={group.count}
          truncated={group.truncated} shown={group.examples.length}>
          {group.examples.map(item => <li key={item.id}>
            <strong>{item.rule}</strong> · {item.source}{item.target && ` → ${item.target}`}
            {` · `}<code>{formatLocs(item.locations, item.location)}</code>
            {item.changed && item.changed_fields && item.previous_values && item.current_values &&
              <> · changed: {item.changed_fields.map(field =>
                `${field} ${formatValue(item.previous_values![field])} → ${formatValue(item.current_values![field])}`).join(", ")}</>}
            {item.evidence.length > 0 && <> · Evidence {item.evidence.join(", ")}</>}
            {` · `}<code>{item.id}</code>
          </li>)}
        </GroupShell>;
      })}
      {MATCH_GROUPS.map(([key, name]) => {
        const group = result[key];
        return <GroupShell key={key} change={key} name={name} count={group.count}
          truncated={group.truncated} shown={group.examples.length}>
          {group.examples.map(item => <li key={`${item.previous_id}:${item.current_id}`}>
            <strong>{item.rule}</strong> · {item.source}{item.target && ` → ${item.target}`}
            {` · `}<code>{item.location_changed
              ? `${formatLocs(item.previous_locations, item.previous_location)} → ${formatLocs(item.current_locations, item.current_location)}`
              : formatLocs(item.current_locations, item.current_location)}</code>
            {item.previous_enclosing_symbols.length > 0 && <> · {item.previous_enclosing_symbols.join(", ")}</>}
            {(item.previous_evidence.length > 0 || item.current_evidence.length > 0) &&
              <> · Evidence {item.previous_evidence.join(", ")} → {item.current_evidence.join(", ")}</>}
            {` · `}<code>{item.previous_id}</code> → <code>{item.current_id}</code>
          </li>)}
        </GroupShell>;
      })}
      <GroupShell change="ambiguous_matches" name="Uncertain matches" count={amb.count}
        truncated={amb.truncated} shown={amb.examples.length}>
        {amb.examples.map((item, idx) => <li key={`${item.reason}:${item.old_ids.join(",")}:${item.new_ids.join(",")}:${idx}`}>
          <strong>{item.reasons.length > 1 ? item.reasons.join(", ") : item.reason}</strong> · {item.rule} · {item.source}{item.target && ` → ${item.target}`}
          {` · ${item.old_count} → ${item.new_count}`}
          {item.previous_rule_status || item.current_rule_status
            ? ` · status ${item.previous_rule_status ?? "unknown"} → ${item.current_rule_status ?? "unknown"}` : null}
          {item.unknown_kind ? ` (${item.unknown_kind})` : null}
          {item.previous_rule_hold_count !== undefined || item.current_rule_hold_count !== undefined
            ? ` · holds ${item.previous_rule_hold_count ?? "unknown"} → ${item.current_rule_hold_count ?? "unknown"}` : null}
          {item.old_ids.length > 0 && <> · old <code>{item.old_ids.join(", ")}</code></>}
          {item.new_ids.length > 0 && <> · new <code>{item.new_ids.join(", ")}</code></>}
        </li>)}
      </GroupShell>
    </div>
    <p>{flags}
      {` · Unmatched +${result.unmatched_new_count} / −${result.unmatched_old_count}`}
      {result.persisting_changed_count > 0 ? ` · ${result.persisting_changed_count} persisting changed` : null}
      {ambSummary.groups > 0
        ? ` · Uncertain: ${ambSummary.new_only_findings} new-only, ${ambSummary.old_only_findings} old-only, ${ambSummary.both_sides_old_findings}/${ambSummary.both_sides_new_findings} both sides`
        : null}
      {` · Gaps ${before.gaps_count} → ${after.gaps_count} · UNKNOWN rules ${before.counts.UNKNOWN} → ${after.counts.UNKNOWN}`}</p>
    <p>{result.caution}</p>
  </section>;
}
