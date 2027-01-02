import { memberLabels } from "../model/review-model.js";
import type {
  ReviewFinding, ReviewLocation, ReviewObservedAccess, ReviewResponse,
} from "../model/review-model.js";
import type { InterfaceAccessScope, RelationshipContext, ReviewState } from "../workspace/contracts.js";
import { Source } from "./Source.js";

function shortRev(value: string | null): string {
  if (!value) return "not published";
  return value.replace(/^[a-z0-9]+:/, "").slice(0, 12);
}

function formatCount(value: number | null | undefined): string {
  return value === null ? "not measured" : value === undefined ? "not published" : value.toLocaleString();
}

function shown(delivered: number, total: number | null) {
  if (total === null) return `${delivered} shown · total unknown`;
  return delivered < total ? `${delivered} of ${total} shown · truncated` : delivered;
}

function emptyPage(total: number | null) {
  return <p className="inspector-muted">{total === null
    ? "No records were delivered. The total is unknown."
    : "The response was truncated. No records were delivered for this section."}</p>;
}

function LocationButtons({
  locations, prefix, references, snapshot, focused,
}: { locations: readonly ReviewLocation[]; prefix: string; references?: readonly (string | null)[]; snapshot: string; focused?: boolean }) {
  if (locations.length === 0) return <span className="inspector-muted">Site location not published.</span>;
  const selected = focused
    ? locations.findIndex((loc, idx) => Boolean(references === undefined ? loc.reference : references[idx]))
    : -1;
  return <ul className="inspector-review-locations">
    {locations.map((loc, idx) => (
      <li key={`${prefix}:${loc.path}:${loc.line}:${idx}`}>
        <Source snapshot={snapshot} autoOpen={idx === selected} reference={references === undefined ? loc.reference : references[idx]} path={loc.path} line={Math.max(1, loc.line)} label={`${loc.path}:${loc.line}`} />
      </li>
    ))}
  </ul>;
}

function AccessItem({ site, snapshot, withComponents, observation }: { site: ReviewObservedAccess; snapshot: string; withComponents?: boolean; observation?: boolean }) {
  return <li className="inspector-review-item" data-condition={observation ? undefined : site.condition}>
    {withComponents && <strong>{site.source_component ?? site.source_module ?? "Unknown source"} → {site.target_component ?? site.target_module ?? "Unknown target"}</strong>}
    <div className="inspector-review-row-head">
      {!observation && <span className="inspector-condition-badge" data-condition={site.condition}>{site.condition}</span>}
      <code className="inspector-id">{site.binding || site.symbol || site.relation_id}</code>
      <span className="inspector-muted">{site.kind} · {site.resolution}</span>
    </div>
    <div className="inspector-muted">
      Published ID: <code className="inspector-id" data-published-id={site.relation_id}>{site.relation_id}</code>
    </div>
    {site.condition === "covered" && site.contract_declaration ? (
      <div className="inspector-muted">
        Granted by <code>{site.contract_declaration}</code>
        {site.granted_operation ? <> · op <code>{site.granted_operation}</code></> : null}
      </div>
    ) : null}
    {site.condition === "uncovered" ? (
      <div className="inspector-muted">
        Eval findings: {(site.finding_ids ?? []).filter(Boolean).join(", ") || "unlisted"}
        {site.causes?.length ? ` · ${site.causes.join("; ")}` : ""}
      </div>
    ) : null}
    {!observation && site.condition === "undecided" ? (
      <div className="inspector-muted">
        {site.reason ?? "Missing relevant verification evidence."}
        {site.gap_ids?.length ? ` · Gaps: ${site.gap_ids.join(", ")}` : ""}
      </div>
    ) : null}
    <LocationButtons locations={site.locations} prefix={site.relation_id} snapshot={snapshot} />
  </li>;
}

export function InterfaceAccesses({ scope, review }: { scope: InterfaceAccessScope; review: ReviewState }) {
  const { data } = review;
  const bound = data && data.snapshot === scope.snapshot && data.evaluated_contract_revision === scope.revision &&
    data.provider === scope.provider && data.consumer === (scope.consumer ?? "");
  return <section className="di-access" aria-label="Observed provider accesses">
    <h2>{scope.consumer ? `${scope.consumer} → ${scope.provider}` : `Accesses to ${scope.provider}`}</h2>
    <p>Evidence scope: provider accesses. Caller attribution to this interface operation: UNKNOWN.</p>
    {review.status === "loading" || review.status === "idle" ? <p role="status">Loading observed accesses…</p>
      : !bound ? <p role="status">Observed accesses: UNKNOWN. <button onClick={review.retry}>Retry</button></p>
      : <>
        <p>{data.observed_accesses.length} loaded of {formatCount(data.counts.underlying_sites)} underlying sites
          {" · "}{formatCount(data.counts.unresolved_sites)} unresolved</p>
        <ul className="inspector-review-list">{data.observed_accesses.map(site =>
          <AccessItem key={site.relation_id} site={site} snapshot={scope.snapshot} withComponents />)}</ul>
        {data.truncated && data.next_cursor && <button type="button" onClick={review.loadMore}>Load more observed sites</button>}
        {!data.observed_accesses.length && <p>No observed accesses are published on this page.</p>}
      </>}
  </section>;
}

function BoundarySummary({ data }: { data: ReviewResponse }) {
  const boundary = data.component_boundary;
  if (!boundary) return null;
  return <details className="inspector-review-section" data-review-section="boundary">
    <summary>Component boundary ({boundary.component})</summary>
    <dl className="inspector-identity">
      <div><dt>Inbound grants</dt><dd>{boundary.inbound_grants.toLocaleString()} declared grants</dd></div>
      <div><dt>Outbound grants</dt><dd>{boundary.outbound_grants.toLocaleString()} declared grants</dd></div>
      <div><dt>Internal</dt><dd>{formatCount(boundary.internal_relationships)} relationships</dd></div>
      <div><dt>Cross-component</dt><dd>{formatCount(boundary.cross_component_relationships)} relationships</dd></div>
      <div><dt>Outside view</dt><dd>{formatCount(boundary.outside_view_relationships)} relationships</dd></div>
    </dl>
  </details>;
}

function FindingDetails({ finding, snapshot, focused }: {
  finding: ReviewFinding; snapshot: string; focused?: boolean;
}) {
  const evidence = Array.isArray(finding.evidence) ? finding.evidence.filter(id => typeof id === "string") : [];
  return <>
    <div><strong>{finding.id ?? "ID not published"}</strong> · <code>{finding.rule}</code> · {finding.cause}</div>
    {(focused || !finding.id || !finding.locations.length) && <>
      <div className="inspector-muted">Source: <code>{finding.source || "not published"}</code></div>
      <div className="inspector-muted">Target: <code>{finding.target || "not published"}</code></div>
      {evidence.length > 0 && <div className="inspector-muted">Evidence IDs: <code>{evidence.join(", ")}</code></div>}
    </>}
    {finding.observed_binding && <div className="inspector-muted">Observed binding: <code>{finding.observed_binding}</code></div>}
    {finding.contract_declaration && <div className="inspector-muted">Contract declaration: <code>{
      typeof finding.contract_declaration === "string" ? finding.contract_declaration : JSON.stringify(finding.contract_declaration)
    }</code></div>}
    {finding.guidance && <div className="inspector-muted" data-finding-guidance="">Fix: {finding.guidance}</div>}
    <LocationButtons snapshot={snapshot} locations={finding.locations} references={finding.source_references}
      prefix={finding.id ?? "finding"} focused={focused} />
  </>;
}

export interface SelectedRelationSummary {
  readonly kind: string;
  readonly kindLabel: string;
  readonly unresolvedTarget: boolean;
}

function coverageStatus(data: ReviewResponse): { partial: boolean; text: string | null } {
  if (!data.verification_evidence_present && data.verification_mode === "target") {
    return { partial: true, text: null };
  }
  const cov = data.coverage;
  if (!cov) {
    return {
      partial: true,
      text: "Coverage status is not published for this snapshot; zero matching records do not prove absence.",
    };
  }
  const notes: string[] = [];
  if (cov.complete === false) notes.push("snapshot coverage is incomplete");
  else if (cov.complete !== true) notes.push("snapshot coverage completeness is unknown");
  if (cov.truncated === true) notes.push("snapshot coverage is truncated");
  else if (cov.truncated !== false) notes.push("snapshot truncation status is unknown");
  if (cov.call_coverage_partial === true) notes.push("call coverage is partial");
  else if (cov.call_coverage_partial !== false) notes.push("call coverage is not confirmed");
  if (!notes.length) return { partial: false, text: null };
  return {
    partial: true,
    text: `Partial coverage (${notes.join("; ")}). Zero matching records do not prove absence.`,
  };
}

export function RelationshipReview({ review, mode = "pair", focus, snapshot, selectedRelation }: {
  review: ReviewState;
  mode?: "pair" | "component";
  focus?: RelationshipContext["focus"];
  snapshot?: string;
  selectedRelation?: SelectedRelationSummary;
}) {
  // The selected finding may be outside the bounded relationship page.
  return <>
    {focus && focus.snapshot === snapshot && <section aria-label="Selected finding" className="inspector-review">
      <h3>Selected finding</h3>
      <FindingDetails finding={focus.finding} snapshot={focus.snapshot} focused />
    </section>}
    <ScopeReview review={review} mode={mode} selectedRelation={selectedRelation} />
  </>;
}

function ScopeReview({ review, mode, selectedRelation }: {
  review: ReviewState;
  mode: "pair" | "component";
  selectedRelation?: SelectedRelationSummary;
}) {
  if (review.status === "idle") return null;
  if (review.status === "loading" && !review.data) {
    return <section className="inspector-review" aria-label="Architecture intent vs implementation">
      <p role="status" className="inspector-muted">Loading scoped review…</p>
    </section>;
  }
  if (review.status === "error" && !review.data) {
    return <section className="inspector-review" aria-label="Architecture intent vs implementation">
      <p role="alert">{review.error ?? "Review unavailable."}{" "}
        <button type="button" onClick={review.retry}>Retry</button></p>
    </section>;
  }
  const data = review.data;
  if (!data) return null;
  const { drilldown } = data;
  const total = (key: keyof NonNullable<typeof drilldown>, delivered: number) =>
    drilldown?.[key]?.total ?? (data.truncated ? null : delivered);
  const grants = total("contract_grants", data.contract_grants.length);
  const findings = total("findings", data.findings.length);
  const gaps = total("coverage_gaps", data.coverage_gaps.length);
  const planned = total("planned_declarations", data.planned_declarations.length);
  const targets = total("known_targets", data.known_targets.length);
  const totalSites = data.counts.underlying_sites;
  const loadedSites = data.observed_accesses.length;
  const isTargetOnly = !data.verification_evidence_present && data.verification_mode === "target";
  const hasPair = Boolean(data.consumer && data.provider);
  const coverage = coverageStatus(data);
  const declaredGrants = data.counts.declared_grants ?? grants;
  const partialPage = data.truncated || (totalSites !== null && loadedSites < totalSites);

  const isPairContext = hasPair && !selectedRelation?.unresolvedTarget;

  return <section className="inspector-review"
    aria-label={selectedRelation ? (isPairContext ? "Broader pair context" : "Broader consumer context") : "Architecture intent vs implementation"}
    data-broader-context={selectedRelation ? "true" : undefined}
    data-verification-mode={data.verification_mode} data-freshness={data.input_freshness}>
    {selectedRelation ? (
      <header className="inspector-broader-header">
        <h3>{isPairContext ? "Broader pair context" : "Broader consumer context"}</h3>
        <p className="inspector-muted">
          {selectedRelation.unresolvedTarget
            ? `Target is unresolved; broader outbound evidence for ${data.component || data.consumer || "this source"} is separate from the selected ${selectedRelation.kindLabel} above.`
            : hasPair
              ? `All published evidence for ${data.consumer} → ${data.provider} (imports, calls, grants and Eval findings), separate from the selected ${selectedRelation.kindLabel} above.`
              : `Target is outside owned components; broader outbound evidence for ${data.component || data.consumer || "this source"} is separate from the selected ${selectedRelation.kindLabel} above.`}
        </p>
      </header>
    ) : null}
    {hasPair && mode === "pair" ? (
      <div className="inspector-review-endpoints" data-consumer={data.consumer} data-provider={data.provider}>
        <span>Consumer: <strong>{data.consumer}</strong></span>
        <span aria-hidden="true"> → </span>
        <span>Provider: <strong>{data.provider}</strong></span>
        {data.counts.scope ? <span className="inspector-muted"> · Scope: <code>{data.counts.scope}</code></span> : null}
      </div>
    ) : null}

    <div className="inspector-unit-counts" data-review-section="unit-counts" role="group" aria-label="Evidence counts by unit">
      <dl className="inspector-identity">
        <div><dt>Import statements</dt><dd>{formatCount(data.counts.import_statements)}</dd></div>
        <div><dt>Imported names</dt><dd>{formatCount(data.counts.imported_names)}</dd></div>
        <div><dt>Call sites</dt><dd>{formatCount(data.counts.call_sites)}</dd></div>
        <div><dt>Declared grants</dt><dd>{formatCount(declaredGrants)}</dd></div>
        <div><dt>Unresolved sites</dt><dd>{formatCount(data.counts.unresolved_sites)}</dd></div>
      </dl>
      <p className="inspector-muted">
        Statements, imported names, call sites and grants are counted separately. Not measured means evidence is missing, not zero.
      </p>
    </div>

    {coverage.text ? (
      <p className="inspector-review-disclosure" role="status" data-review-coverage="partial">
        {coverage.text}
      </p>
    ) : null}

    {data.missing_verification_evidence ? (
      <p className="inspector-review-disclosure" role="status" data-missing-verification="true">
        {data.missing_verification_evidence}
      </p>
    ) : null}

    {data.verification_evidence_present ? (
      <details open={mode === "pair"} className="inspector-review-section" data-review-section="eval-findings">
        <summary>Canonical Eval findings ({shown(data.findings.length, findings)}) &amp; gaps ({shown(data.coverage_gaps.length, gaps)})</summary>
        <p className="inspector-muted">Canonical rule verdicts published by Eval (no synthetic edge verdict).</p>
        {findings === 0 ? (
          <p className="inspector-muted">No Eval findings in this scope.</p>
        ) : !data.findings.length ? emptyPage(findings) : (
          <ul className="inspector-review-list">
            {data.findings.map((finding, idx) => (
              <li key={finding.id ?? `${finding.rule}:${idx}`} className="inspector-review-item" data-finding-id={finding.id ?? ""} data-requires-cause={finding.requires_cause?.kind ?? ""}>
                <FindingDetails finding={finding} snapshot={data.snapshot} />
              </li>
            ))}
          </ul>
        )}
        {data.coverage_gaps.length > 0 ? (
          <>
            <h4>Scope gaps ({shown(data.coverage_gaps.length, gaps)})</h4>
            <ul className="inspector-review-list">
              {data.coverage_gaps.map((gap, idx) => (
                <li key={gap.gap_row_id ?? gap.fact_id ?? idx} className="inspector-review-item">
                  <code>{gap.kind}</code> · {gap.subject}: {gap.reason}
                </li>
              ))}
            </ul>
          </>
        ) : null}
      </details>
    ) : null}

    <BoundarySummary data={data} />

    {!!data.import_observations && <div>
      <p>Rust access counts use Eval decisions. Import observations are separate.</p>
      <button type="button" onClick={() => review.showImports(!data.imports_only)}>
        {data.imports_only ? "Show evaluated accesses" : `Show import observations (${formatCount(data.import_observations)})`}
      </button>
    </div>}

    {!isTargetOnly && !data.imports_only ? (
      <div className="inspector-review-conditions" role="group" aria-label="Access condition summary">
        <span className="inspector-condition-chip" data-condition="covered">
          covered: {data.condition_counts.covered.toLocaleString()}
        </span>
        <span className="inspector-condition-chip" data-condition="uncovered">
          uncovered: {data.condition_counts.uncovered.toLocaleString()}
        </span>
        <span className="inspector-condition-chip" data-condition="planned_unobserved"
          title="Absence of observation is not proof of absence">
          planned_unobserved: {data.condition_counts.planned_unobserved.toLocaleString()}
        </span>
        <span className="inspector-condition-chip" data-condition="undecided"
          title="Missing relevant evidence or unresolved reference">
          undecided: {data.condition_counts.undecided.toLocaleString()}
        </span>
      </div>
    ) : null}

    <details className="inspector-review-section" data-review-section="grants">
      <summary>Contract declarations &amp; grants ({shown(data.contract_grants.length, grants)})</summary>
      {grants === 0 ? (
        <p className="inspector-muted">No declared requires grant matches this scope.</p>
      ) : !data.contract_grants.length ? emptyPage(grants) : <ul className="inspector-review-list">
        {data.contract_grants.map(grant => <li key={grant.id} className="inspector-review-item">
          <div>
            <code>{grant.declaration}</code>
            {grant.lifecycle === "planned" ? <span className="inspector-condition-badge" data-condition="planned_unobserved">planned</span> : null}
          </div>
          <div className="inspector-muted">
            {grant.consumer} → {grant.provider}
            {grant.rationale ? ` · ${grant.rationale}` : ""}
          </div>
          {grant.granted_operations.length > 0 ? (
            <div className="inspector-muted">Permitted ops: <code>{grant.granted_operations.join(", ")}</code></div>
          ) : null}
          {grant.type_bindings.length > 0 ? (
            <div className="inspector-muted">Types: <code>{grant.type_bindings.join(", ")}</code></div>
          ) : null}
          {grant.uses.length > 0 ? (
            <div className="inspector-muted">
              Uses members: {grant.uses.map(u => `${u.type} (${memberLabels(u).join(", ")})`).join("; ")}
            </div>
          ) : null}
        </li>)}
      </ul>}
    </details>

    {planned !== 0 ? (
      <details open={mode === "pair"} className="inspector-review-section" data-review-section="planned">
        <summary>Planned declarations ({shown(data.planned_declarations.length, planned)})</summary>
        {!data.planned_declarations.length ? emptyPage(planned) : <>
          <p className="inspector-muted">
            Planned declarations lack observed implementation in this snapshot; absence of observation is not absence.
          </p>
          <ul className="inspector-review-list">
            {data.planned_declarations.map(plan => (
              <li key={`${plan.declaration}:${plan.binding}`} className="inspector-review-item" data-condition="planned_unobserved">
                <div>
                  <span className="inspector-condition-badge" data-condition="planned_unobserved">{plan.condition}</span>
                  <code>{plan.declaration}</code>
                </div>
                <div className="inspector-muted">
                  Operation: <code>{plan.operation ?? "unspecified"}</code> · Binding: <code>{plan.binding}</code>
                </div>
                <div className="inspector-muted">{plan.note}</div>
              </li>
            ))}
          </ul>
        </>}
      </details>
    ) : null}

    {data.migration_candidates.length > 0 ? (
      <details open={mode === "pair"} className="inspector-review-section" data-review-section="migration-candidates">
        <summary>Indirect migration candidates ({data.migration_candidates.length})</summary>
        {data.migration_candidates.map((cand, idx) => (
          <div key={idx} className="inspector-review-candidate" data-equivalence-inferred={String(cand.equivalence_inferred)}>
            <p className="inspector-muted">
              <strong>Indirect migration candidate (equivalence_inferred: false)</strong> — {cand.note}
            </p>
            <div className="inspector-muted">
              Proposed: {cand.planned_declarations.map(p => `${p.operation ?? p.binding} (${p.declaration})`).join(", ")}
            </div>
            <ul className="inspector-review-list">
              {cand.observed_sites.map(site => (
                <li key={`cand:${site.relation_id}`} className="inspector-review-item">
                  <code>{site.binding || site.symbol || site.relation_id}</code>{" "}
                  <span className="inspector-condition-badge" data-condition={site.condition}>{site.condition}</span>
                  <LocationButtons snapshot={data.snapshot} locations={site.locations} prefix={`cand-${site.relation_id}`} />
                </li>
              ))}
            </ul>
          </div>
        ))}
      </details>
    ) : null}

    {!isTargetOnly ? (
      <details open={mode === "pair"} className="inspector-review-section" data-review-section="observed-accesses">
        <summary>
          {data.imports_only ? "Import observations" : "Observed bindings & access sites"} ({data.observed_accesses.length} shown
          {data.counts.underlying_sites !== null ? ` of ${data.counts.underlying_sites} underlying sites` : ""}
          {partialPage ? " · partial page" : ""})
        </summary>
        {partialPage && loadedSites > 0 ? (
          <p className="inspector-muted" role="status">
            Partial page: showing {loadedSites.toLocaleString()} of {formatCount(totalSites)} sites.
          </p>
        ) : null}
        {totalSites === null ? (
          <p className="inspector-muted">Access site count is not measured in this snapshot (missing evidence, not zero).</p>
        ) : totalSites === 0 ? (
          <p className="inspector-muted">
            {coverage.partial
              ? "No observed access sites in this scope (0 matching records; coverage is partial, so absence is not proven)."
              : "No observed access sites in this scope."}
          </p>
        ) : !loadedSites ? emptyPage(totalSites) : (
          <ul className="inspector-review-list">
            {data.observed_accesses.map(site => <AccessItem key={site.relation_id} site={site} snapshot={data.snapshot} observation={data.imports_only} />)}
          </ul>
        )}
        {data.truncated && data.next_cursor ? (
          <button type="button" onClick={review.loadMore}>Load more observed sites</button>
        ) : null}
      </details>
    ) : null}

    {!isTargetOnly ? (
      <details open={mode === "pair"} className="inspector-review-section" data-review-section="targets-and-unresolved">
        <summary>
          Known targets ({shown(data.known_targets.length, targets)}) &amp; unresolved sites ({formatCount(data.counts.unresolved_sites)})
        </summary>
        <h4>Known resolved targets ({shown(data.known_targets.length, targets)})</h4>
        {targets === 0 ? (
          <p className="inspector-muted">None in scope.</p>
        ) : !data.known_targets.length ? emptyPage(targets) : (
          <ul className="inspector-review-list">
            {data.known_targets.map(target => <li key={target}><code>{target}</code></li>)}
          </ul>
        )}
        <h4>Unresolved sites ({shown(data.unresolved_sites.length, data.counts.unresolved_sites)})</h4>
        {data.counts.unresolved_sites === null ? (
          <p className="inspector-muted">Unresolved site count is not measured (missing evidence, not zero).</p>
        ) : data.counts.unresolved_sites === 0 ? (
          <p className="inspector-muted">
            {coverage.partial
              ? "0 unresolved sites in scope (coverage is partial; unmeasured sites may remain)."
              : "0 unresolved sites in scope."}
          </p>
        ) : !data.unresolved_sites.length ? emptyPage(data.counts.unresolved_sites) : (
          <ul className="inspector-review-list">
            {data.unresolved_sites.map(site => <AccessItem key={`unres:${site.relation_id}`} site={site} snapshot={data.snapshot} />)}
          </ul>
        )}
      </details>
    ) : null}

    <details className="inspector-review-section" data-review-section="provenance">
      <summary>Review provenance, units &amp; integrity</summary>
      <dl className="inspector-identity">
        <div><dt>Snapshot ID</dt><dd className="inspector-id">{data.snapshot_id}</dd></div>
        <div><dt>Live contract rev</dt><dd className="inspector-id" title={data.live_contract_revision ?? undefined}>{shortRev(data.live_contract_revision)}</dd></div>
        <div><dt>Evaluated rev</dt><dd className="inspector-id" title={data.evaluated_contract_revision ?? undefined}>{shortRev(data.evaluated_contract_revision)}</dd></div>
        <div><dt>Source commit</dt><dd className="inspector-id" title={data.source_commit ?? undefined}>{shortRev(data.source_commit)}</dd></div>
        <div><dt>Input freshness</dt><dd>{data.input_freshness}</dd></div>
        <div><dt>Stored integrity</dt><dd title={data.stored_integrity_reason}>{data.stored_integrity}</dd></div>
        <div><dt>Review scope</dt><dd>{data.counts.scope}</dd></div>
        <div><dt>Loaded sites</dt><dd>{formatCount(totalSites === null ? null : loadedSites)}</dd></div>
        <div><dt>Total sites</dt><dd>{formatCount(totalSites)}</dd></div>
        <div><dt>Sites not loaded</dt><dd>{formatCount(totalSites === null ? null : totalSites - loadedSites)}</dd></div>
        <div><dt>Unresolved</dt><dd>{formatCount(data.counts.unresolved_sites)} unresolved sites</dd></div>
        <div><dt>Truncated</dt><dd>{data.truncated ? data.next_cursor ? "yes (more pages available)" : "yes" : "no"}</dd></div>
      </dl>
    </details>
  </section>;
}
