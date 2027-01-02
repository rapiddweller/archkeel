import type { MapEdge, MapResponse, StudioItem } from "../model/studio-model.js";
import type { EdgeBundle } from "../workspace/contracts.js";
import { AggregateDisclosure, Bundle } from "./Bundle.js";
import { Edge } from "./Edge.js";
import { Source } from "./Source.js";
import { count, relationKind } from "./view-model.js";

export function endpointLabel(
  id: string | null,
  fallbackName: string | null | undefined,
  known: readonly StudioItem[],
): string {
  if (id === null) return "Unresolved target";
  const found = known.find(item => item.id === id);
  return found?.display_name ?? found?.name ?? fallbackName ?? id;
}

export function selectedUnitCount(kind: string, value: number | null | undefined, aggregate?: boolean): string {
  if (value === null) return "not measured";
  const n = value ?? (aggregate ? undefined : 1);
  if (n === undefined) return "not established";
  const plural = n === 1 ? "" : "s";
  if (kind === "call" || kind === "source_call") return `${n.toLocaleString()} call site${plural}`;
  if (kind === "import_site" || kind === "inferred_receiver") return `${n.toLocaleString()} imported name${plural}`;
  if (kind === "import") return `${n.toLocaleString()} import record${plural}`;
  if (kind === "requires") return `${n.toLocaleString()} declared grant${plural}`;
  if (kind === "interface") return `${n.toLocaleString()} declared interface${plural}`;
  return `${n.toLocaleString()} record${plural}`;
}

export function scopeCoverageNotice(response: MapResponse, kinds: readonly string[]): string | null {
  const reasons: string[] = [];
  if (!response.scope_complete || response.scope_truncated) reasons.push("scope page truncated");
  if (response.coverage?.complete === false) reasons.push("snapshot coverage incomplete");
  else if (response.coverage?.complete === null) reasons.push("snapshot coverage unknown");
  if (response.coverage?.truncated === true) reasons.push("snapshot coverage truncated");
  const isCall = kinds.some(k => k === "call" || k === "source_call");
  if (isCall && response.coverage?.call_coverage_partial === true) reasons.push("call coverage partial");
  if (!reasons.length) return null;
  return `Partial coverage (${reasons.join("; ")}). Missing or zero matching records do not prove absence.`;
}

function bundleCountSummary(bundle: EdgeBundle): string {
  const byKind = new Map<string, number>();
  for (const rel of bundle.relations) {
    byKind.set(rel.kind, (byKind.get(rel.kind) ?? 0) + (rel.count ?? 1));
  }
  return [...byKind.entries()].map(([kind, total]) => selectedUnitCount(kind, total)).join(" · ");
}

export function SelectedRelation({
  edge, bundle, response, known, complete,
}: {
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  response: MapResponse;
  known: readonly StudioItem[];
  complete: boolean;
}) {
  if (!bundle && !edge) return null;
  const scopeNode = response.scope_chain.at(-1);
  const scopeLabel = scopeNode?.display_name ?? scopeNode?.name ?? response.parent;
  const kinds = bundle ? [...new Set(bundle.relations.map(r => r.kind))] : edge ? [edge.kind] : [];
  const coverageNotice = scopeCoverageNotice(response, kinds);

  if (bundle) {
    const sourceLabel = bundle.source.display_name ?? bundle.source.name;
    const targetLabel = bundle.target.display_name ?? bundle.target.name;
    const direction = `${sourceLabel} → ${targetLabel}`;
    const resolutions = [...new Set(bundle.relations.map(r => r.resolution))].join(", ");
    return <section aria-label="Selected evidence" className="inspector-selected-evidence"
      data-selected-kind={bundle.kind} data-selected-direction={direction}>
      <h3>Selected evidence</h3>
      <dl className="inspector-identity">
        <div><dt>Source</dt><dd>{sourceLabel}</dd></div>
        <div><dt>Target</dt><dd>{targetLabel}</dd></div>
        <div><dt>Direction</dt><dd>{direction}</dd></div>
        <div><dt>Evidence kind</dt><dd>{bundle.kind} ({kinds.join(", ")})</dd></div>
        <div><dt>Resolution</dt><dd>{resolutions}</dd></div>
        <div><dt>Origin</dt><dd>{bundle.origin}</dd></div>
        <div><dt>Scope</dt><dd>{scopeLabel}</dd></div>
        <div><dt>Counts</dt><dd>{bundleCountSummary(bundle)}</dd></div>
      </dl>
      {coverageNotice ? <p className="inspector-review-disclosure" role="status">{coverageNotice}</p> : null}
      <Bundle key={`${response.snapshot}:${bundle.source.id}:${bundle.target.id}:${bundle.kind}:${bundle.origin}`}
        bundle={bundle} snapshot={response.snapshot} complete={response.scope_complete && complete} />
    </section>;
  }

  if (!edge) return null;
  const sourceLabel = endpointLabel(edge.source, edge.source_display_name ?? edge.source_name, known);
  const targetLabel = endpointLabel(edge.target, edge.target_display_name ?? edge.target_name, known);
  const direction = `${sourceLabel} → ${targetLabel}`;
  const inlineSites = edge.evidence ?? [];
  const unresolvedTarget = edge.target === null;

  return <section aria-label="Selected evidence" className="inspector-selected-evidence"
    data-selected-kind={edge.kind} data-selected-direction={direction} data-selected-relation-id={edge.id}>
    <h3>Selected evidence</h3>
    <dl className="inspector-identity">
      <div><dt>Source</dt><dd>{sourceLabel}</dd></div>
      <div><dt>Target</dt><dd>{targetLabel}</dd></div>
      <div><dt>Direction</dt><dd>{direction}</dd></div>
      <div><dt>Evidence kind</dt><dd>{relationKind(edge.kind)} (<code>{edge.kind}</code>)</dd></div>
      <div><dt>Resolution</dt><dd>{edge.resolution}</dd></div>
      <div><dt>Origin</dt><dd>{edge.origin}</dd></div>
      <div><dt>Scope</dt><dd>{scopeLabel} · {edge.scope_class}</dd></div>
      <div><dt>Selected count</dt><dd>{selectedUnitCount(edge.kind, edge.count, edge.aggregate)}</dd></div>
    </dl>
    {unresolvedTarget ? <p className="inspector-review-disclosure" role="status" data-unresolved-target="true">
      Target is unresolved ({edge.resolution}).{edge.reason ? ` ${edge.reason}` : ""} No target component is established for this relation.
      {edge.declaration_target ? <> Scan declaration hint: <code>{edge.declaration_target.name}</code>.</> : null}
    </p> : null}
    {coverageNotice ? <p className="inspector-review-disclosure" role="status">{coverageNotice}</p> : null}
    {edge.aggregate_id ? (
      <AggregateDisclosure id={edge.aggregate_id} snapshot={response.snapshot} initialOpen />
    ) : inlineSites.length > 0 ? (
      <div className="inspector-selected-sites">
        <h4>Selected source locations ({count(inlineSites.length)})</h4>
        <ul className="inspector-review-locations">
          {inlineSites.map((site, idx) => (
            <li key={`${site.path}:${site.line}:${idx}`}>
              <Source snapshot={response.snapshot} reference={site.reference} path={site.path}
                line={Math.max(1, site.line)} label={`${site.path}:${site.line}`} />
            </li>
          ))}
        </ul>
      </div>
    ) : edge.origin !== "declared" ? (
      <p className="inspector-muted">Site location not published on this relation record.</p>
    ) : null}
    <div key={`${response.snapshot}:${edge.id}`}>
      <Edge edge={edge} snapshot={response.snapshot} origin={edge.origin} />
    </div>
  </section>;
}
