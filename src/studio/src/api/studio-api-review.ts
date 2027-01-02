import type {
  CanonicalFindingsPage, GroupedFindingsPage, ReviewCondition, ReviewFreshness, ReviewLocation,
  ReviewFinding, ReviewObservedAccess, ReviewResponse,
} from "../model/review-model.js";
import { isCount, isRecord, isStringList } from "./studio-api-records.js";
import { isLineNumber } from "./studio-api-source.js";

const CONDITIONS = new Set<ReviewCondition>(["covered", "uncovered", "planned_unobserved", "undecided"]);
const FRESHNESS = new Set<ReviewFreshness>(["fresh", "stale", "unknown"]);

function isNullableString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

function isFreshness(value: unknown): value is ReviewFreshness {
  return typeof value === "string" && FRESHNESS.has(value as ReviewFreshness);
}

function isCondition(value: unknown): value is ReviewCondition {
  return typeof value === "string" && CONDITIONS.has(value as ReviewCondition);
}

export function isReviewLocation(value: unknown): value is ReviewLocation {
  // Line 0 is whole-file evidence, such as the module that an unused required grant cites.
  return isRecord(value) && typeof value.path === "string" && (value.line === 0 || isLineNumber(value.line)) &&
    (value.reference === undefined || isNullableString(value.reference));
}

function isObservedAccess(value: unknown): value is ReviewObservedAccess {
  return isRecord(value) && typeof value.relation_id === "string" && typeof value.kind === "string" &&
    isNullableString(value.source_component) && isNullableString(value.target_component) &&
    typeof value.binding === "string" && isCondition(value.condition) &&
    Array.isArray(value.locations) && value.locations.every(isReviewLocation) &&
    isStringList(value.evidence_ids);
}

function isRationales(value: unknown): value is Record<string, string | { text: string }> {
  return isRecord(value) && Object.values(value).every(
    entry => typeof entry === "string" || (isRecord(entry) && typeof entry.text === "string"),
  );
}

function isFindingsList(value: unknown): boolean {
  return Array.isArray(value) && value.every(row =>
    isRecord(row) && typeof row.rule === "string" && typeof row.cause === "string" &&
    typeof row.source === "string" && isNullableString(row.target) &&
    (row.observed_binding === undefined || isNullableString(row.observed_binding)) &&
    (row.contract_declaration === undefined || isNullableString(row.contract_declaration) ||
      isRecord(row.contract_declaration)) &&
    (row.guidance === undefined || isNullableString(row.guidance)) &&
    isNullableString(row.source_component) && isNullableString(row.target_component) &&
    (row.detail_truncated === undefined || (row.detail_truncated === true && typeof row.finding_row === "string")) &&
    (row.summary_truncated_fields === undefined || isStringList(row.summary_truncated_fields)) &&
    Array.isArray(row.locations) && row.locations.every(isReviewLocation) &&
    (row.source_references === undefined || (Array.isArray(row.source_references) &&
      row.source_references.length === row.locations.length && row.source_references.every(isNullableString))));
}

function isFinding(value: unknown): value is ReviewFinding {
  if (!isRecord(value) || !isFindingsList([value])) return false;
  const cause = value.requires_cause;
  return isNullableString(value.id) && isStringList(value.evidence) &&
    (value.finding_row === undefined || typeof value.finding_row === "string") &&
    (value.status === undefined || typeof value.status === "string") &&
    (value.origin === undefined || typeof value.origin === "string") &&
    (value.rationale === undefined || isNullableString(value.rationale)) &&
    (value.from_declared_reach === undefined || typeof value.from_declared_reach === "boolean") &&
    (value.source_element === undefined || isNullableString(value.source_element)) &&
    (value.target_element === undefined || isNullableString(value.target_element)) &&
    (value.source_module_element === undefined || isNullableString(value.source_module_element)) &&
    (cause === undefined || (isRecord(cause) &&
      (cause.kind === "undeclared" || cause.kind === "missing_port" || cause.kind === "unused_required_grant" ||
       (cause.kind === "denied_member" && typeof cause.type_name === "string" && typeof cause.member === "string"))));
}

export function decodeFindingDetail(value: unknown): ReviewFinding {
  if (!isFinding(value)) throw new Error("Invalid finding detail.");
  return value;
}

function isContractGrant(value: unknown): boolean {
  return isRecord(value) && typeof value.id === "string" && typeof value.consumer === "string" &&
    typeof value.provider === "string" && typeof value.declaration === "string" &&
    isStringList(value.granted_operations) && isStringList(value.through) &&
    isStringList(value.type_bindings) &&
    Array.isArray(value.uses) && value.uses.every(
      use => isRecord(use) && typeof use.type === "string" && isStringList(use.members) &&
        (use.projection === undefined || use.projection === true),
    );
}

function isPlannedDeclaration(value: unknown): boolean {
  return isRecord(value) && typeof value.component === "string" &&
    typeof value.provider === "string" && isNullableString(value.interface) &&
    isNullableString(value.operation) && typeof value.binding === "string" &&
    typeof value.declaration === "string" && value.lifecycle === "planned" &&
    value.condition === "planned_unobserved" && value.absence_is_not_proof_of_absence === true &&
    typeof value.note === "string";
}

function isMigrationCandidate(value: unknown): boolean {
  return isRecord(value) && value.kind === "indirect_migration_candidate" &&
    value.equivalence_inferred === false && typeof value.note === "string" &&
    Array.isArray(value.planned_declarations) && value.planned_declarations.every(
      p => isRecord(p) && typeof p.declaration === "string" && typeof p.binding === "string" &&
        isNullableString(p.operation) && typeof p.condition === "string",
    ) &&
    Array.isArray(value.observed_sites) && value.observed_sites.every(
      s => isRecord(s) && typeof s.relation_id === "string" && typeof s.binding === "string" &&
        isNullableString(s.symbol) && typeof s.condition === "string" &&
        isNullableString(s.evidence_id) && Array.isArray(s.locations) && s.locations.every(isReviewLocation),
    );
}

function isCoverageGap(value: unknown): boolean {
  return isRecord(value) && typeof value.kind === "string" && typeof value.reason === "string" &&
    (value.subject === undefined || isNullableString(value.subject)) &&
    (value.subjects === undefined || isStringList(value.subjects)) &&
    (value.rule === undefined || isNullableString(value.rule)) &&
    (value.action === undefined || isNullableString(value.action));
}

function isInterfaceImplementation(value: unknown): boolean {
  return isRecord(value) && typeof value.provider === "string" && typeof value.interface === "string" &&
    typeof value.operation === "string" && isNullableString(value.binding) &&
    isCount(value.covered_sites) && isCount(value.violation_sites) &&
    isNullableString(value.definition_id) && isNullableString(value.source_reference) &&
    (value.definition_evidence === "observed" || value.definition_evidence === "unknown") &&
    (value.source_evidence === "reference_published" || value.source_evidence === "unknown" ||
      (value.source_evidence === "binding_reference" && value.definition_evidence === "unknown" &&
        value.definition_id === null && !!value.binding && !!value.source_reference));
}

export function decodeReviewResponse(value: unknown): ReviewResponse {
  if (!isRecord(value) || typeof value.snapshot !== "string" || typeof value.snapshot_id !== "string" ||
      (value.missing_topology_components !== undefined && !isStringList(value.missing_topology_components)) ||
      (value.coverage != null && (!isRecord(value.coverage) ||
        (value.coverage.complete !== null && typeof value.coverage.complete !== "boolean") ||
        (value.coverage.truncated !== null && typeof value.coverage.truncated !== "boolean") ||
        (value.coverage.call_coverage_partial !== undefined &&
          value.coverage.call_coverage_partial !== null &&
          typeof value.coverage.call_coverage_partial !== "boolean"))) ||
      typeof value.verification_mode !== "string" || typeof value.verification_evidence_present !== "boolean" ||
      !isNullableString(value.missing_verification_evidence) ||
      !isNullableString(value.live_contract_revision) || !isNullableString(value.evaluated_contract_revision) ||
      !isNullableString(value.source_commit) || !isNullableString(value.source_digest) ||
      !isFreshness(value.input_freshness) || !isFreshness(value.freshness) ||
      typeof value.stored_integrity !== "string" || typeof value.stored_integrity_reason !== "string" ||
      !isNullableString(value.consumer) || !isNullableString(value.provider) ||
      (value.drilldown !== undefined && (!isRecord(value.drilldown) || !Object.values(value.drilldown).every(entry =>
        isRecord(entry) && isCount(entry.total) && isCount(entry.returned) && entry.returned <= entry.total))) ||
      !Array.isArray(value.contract_grants) || !value.contract_grants.every(isContractGrant) ||
      !Array.isArray(value.planned_declarations) || !value.planned_declarations.every(isPlannedDeclaration) ||
      !Array.isArray(value.migration_candidates) || !value.migration_candidates.every(isMigrationCandidate) ||
      !Array.isArray(value.observed_accesses) || !value.observed_accesses.every(isObservedAccess) ||
      !isStringList(value.known_targets) ||
      !Array.isArray(value.unresolved_sites) || !value.unresolved_sites.every(isObservedAccess) ||
      !isFindingsList(value.findings) ||
      !Array.isArray(value.coverage_gaps) || !value.coverage_gaps.every(isCoverageGap) ||
      (value.interface_implementations !== undefined && value.interface_implementations !== null &&
        (!Array.isArray(value.interface_implementations) || !value.interface_implementations.every(isInterfaceImplementation))) ||
      (value.interface_implementations_total != null && !isCount(value.interface_implementations_total)) ||
      (value.interface_operation_status !== undefined && value.interface_operation_status !== "matched" &&
        value.interface_operation_status !== "not_published" && value.interface_operation_status !== "unavailable")) {
    throw new Error("Invalid relationship review reply.");
  }
  const cond = isRecord(value.condition_counts) ? value.condition_counts : null;
  const counts = isRecord(value.counts) ? value.counts : null;
  const boundary = value.component_boundary;
  if ((value.import_observations !== undefined && !isCount(value.import_observations)) ||
      (value.imports_only !== undefined && typeof value.imports_only !== "boolean") ||
      !cond || !(["covered", "uncovered", "planned_unobserved", "undecided"] as const).every(k => isCount(cond[k])) ||
      !counts || !isCount(counts.drawn_relationships) ||
      !(counts.underlying_sites === null || isCount(counts.underlying_sites)) ||
      !isCount(counts.omitted_relationships) ||
      !(counts.unresolved_sites === null || isCount(counts.unresolved_sites)) ||
      (counts.import_statements !== undefined && counts.import_statements !== null && !isCount(counts.import_statements)) ||
      (counts.imported_names !== undefined && counts.imported_names !== null && !isCount(counts.imported_names)) ||
      (counts.call_sites !== undefined && counts.call_sites !== null && !isCount(counts.call_sites)) ||
      (counts.declared_grants !== undefined && !isCount(counts.declared_grants)) ||
      typeof counts.unit !== "string" || typeof counts.scope !== "string" ||
      typeof value.truncated !== "boolean" || !isNullableString(value.next_cursor) ||
      (boundary !== null && (!isRecord(boundary) ||
        typeof boundary.component !== "string" ||
        !isCount(boundary.inbound_grants) ||
        !isCount(boundary.outbound_grants)))) {
    throw new Error("Invalid relationship review reply.");
  }
  return value as unknown as ReviewResponse;
}

export function decodeGroupedFindingsPage(value: unknown, grouping: GroupedFindingsPage["group_by"] = "pair_cause"): GroupedFindingsPage {
  if (!isRecord(value) || typeof value.snapshot !== "string" || !isFreshness(value.freshness) ||
      value.group_by !== grouping || !Array.isArray(value.items) ||
      !value.items.every(row =>
        isRecord(row) && isNullableString(row.consumer) && isNullableString(row.provider) &&
        (grouping === "pair_binding" ? isNullableString(row.observed_binding) : row.observed_binding === undefined) &&
        typeof row.cause === "string" && isCount(row.count) &&
        isStringList(row.sample_finding_ids) && isStringList(row.rule_ids)) ||
      !isRationales(value.rationales) || !isCount(value.total) || !isCount(value.total_findings) ||
      typeof value.truncated !== "boolean" || !isNullableString(value.next_cursor)) {
    throw new Error("Invalid grouped findings reply.");
  }
  return value as unknown as GroupedFindingsPage;
}

export function decodeCanonicalFindingsPage(value: unknown): CanonicalFindingsPage {
  if (!isRecord(value) || typeof value.snapshot !== "string" || !isFreshness(value.freshness) ||
      !isFindingsList(value.items) || !isRationales(value.rationales) ||
      !isCount(value.total) || typeof value.truncated !== "boolean" || !isNullableString(value.next_cursor)) {
    throw new Error("Invalid canonical findings reply.");
  }
  return value as unknown as CanonicalFindingsPage;
}

export interface ReviewQueryArgs {
  readonly interface_operation?: string;
  readonly consumer?: string;
  readonly provider?: string;
  readonly definition?: string;
  readonly component?: string;
  readonly direction?: "" | "both" | "in" | "out";
  readonly scope_only?: boolean;
  readonly imports_only?: boolean;
  readonly cursor?: string;
  readonly limit?: number;
}

export async function fetchReview(args: ReviewQueryArgs): Promise<ReviewResponse> {
  const query = new URLSearchParams();
  if (args.interface_operation) query.set("interface_operation", args.interface_operation);
  if (args.consumer) query.set("consumer", args.consumer);
  if (args.provider) query.set("provider", args.provider);
  if (args.definition) query.set("definition", args.definition);
  if (args.component) query.set("component", args.component);
  if (args.direction) query.set("direction", args.direction);
  if (args.imports_only) query.set("imports_only", "true");
  if (args.scope_only !== undefined) query.set("scope_only", args.scope_only ? "true" : "false");
  if (args.cursor) query.set("cursor", args.cursor);
  if (args.limit !== undefined) query.set("limit", String(args.limit));
  const response = await fetch("/api/v1/review?" + query);
  if (!response.ok) throw new Error(await response.text());
  return decodeReviewResponse(await response.json());
}
