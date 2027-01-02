import type { SnapshotKind } from "./verification-model.js";

export type ReviewCondition = "covered" | "uncovered" | "planned_unobserved" | "undecided";
export type ReviewFreshness = "fresh" | "stale" | "unknown";

export interface ReviewLocation {
  readonly path: string;
  readonly line: number;
  readonly column?: number | null;
  readonly end_line?: number | null;
  readonly evidence_id?: string | null;
  readonly reference?: string | null;
  readonly part?: string | null;
}

export type MemberUse = {
  readonly type: string;
  readonly members?: readonly string[];
  readonly projection?: true;
};

export function memberLabels(use: MemberUse): readonly string[] {
  return use.projection ? ["public fields", ...use.members ?? []] : use.members ?? [];
}

export interface ReviewGrantUse extends MemberUse {
  readonly members: readonly string[];
  readonly type_binding?: string | null;
}

export interface ReviewContractGrant {
  readonly id: string;
  readonly consumer: string;
  readonly provider: string;
  readonly declaration: string;
  readonly granted_operations: readonly string[];
  readonly through: readonly string[];
  readonly type_bindings: readonly string[];
  readonly uses: readonly ReviewGrantUse[];
  readonly rationale?: string | null;
  readonly decided_by?: string | null;
  readonly lifecycle?: string | null;
  readonly obligation?: string | null;
}

export interface ReviewPlannedDeclaration {
  readonly component: string;
  readonly consumer?: string | null;
  readonly provider: string;
  readonly interface: string | null;
  readonly operation: string | null;
  readonly binding: string;
  readonly declaration: string;
  readonly lifecycle: "planned";
  readonly condition: "planned_unobserved";
  readonly observed_implementation: boolean | null;
  readonly absence_is_not_proof_of_absence: true;
  readonly note: string;
}

export interface ReviewCandidatePlanned {
  readonly declaration: string;
  readonly binding: string;
  readonly operation: string | null;
  readonly condition: string;
}

export interface ReviewCandidateSite {
  readonly relation_id: string;
  readonly binding: string;
  readonly symbol: string | null;
  readonly condition: string;
  readonly evidence_id: string | null;
  readonly locations: readonly ReviewLocation[];
}

export interface ReviewMigrationCandidate {
  readonly kind: "indirect_migration_candidate";
  readonly equivalence_inferred: false;
  readonly planned_declarations: readonly ReviewCandidatePlanned[];
  readonly observed_sites: readonly ReviewCandidateSite[];
  readonly note: string;
}

export interface ReviewObservedAccess {
  readonly relation_id: string;
  readonly fact_id?: string | null;
  readonly kind: string;
  readonly source_component: string | null;
  readonly target_component: string | null;
  readonly source_module: string | null;
  readonly target_module: string | null;
  readonly symbol: string | null;
  readonly binding: string;
  readonly origin: string;
  readonly resolution: string;
  readonly reason?: string | null;
  readonly evidence_id: string | null;
  readonly evidence_ids: readonly string[];
  readonly locations: readonly ReviewLocation[];
  readonly condition: ReviewCondition;
  readonly grant_id?: string | null;
  readonly contract_declaration?: string | null;
  readonly granted_operation?: string | null;
  readonly finding_ids?: readonly (string | null)[];
  readonly rules?: readonly string[];
  readonly causes?: readonly string[];
  readonly contract_declarations?: readonly string[];
  readonly gap_ids?: readonly string[];
}

export interface ReviewFinding {
  readonly id: string | null;
  readonly finding_row?: string;
  readonly rule: string;
  readonly status?: string;
  readonly source_component: string | null;
  readonly target_component: string | null;
  readonly source_element?: string | null;
  readonly target_element?: string | null;
  readonly source_module_element?: string | null;
  readonly source: string;
  readonly target: string | null;
  readonly observed_binding?: string | null;
  readonly contract_declaration?: string | Readonly<Record<string, unknown>> | null;
  readonly cause: string;
  /** Set on `REQUIRES` findings: the one typed cause of Eval. `cause` holds its text. */
  readonly requires_cause?:
    | { readonly kind: "undeclared" | "missing_port" | "unused_required_grant" }
    | { readonly kind: "denied_member"; readonly type_name: string; readonly member: string };
  readonly evidence: readonly string[];
  readonly locations: readonly ReviewLocation[];
  readonly source_references?: readonly (string | null)[];
  readonly detail_truncated?: true;
  readonly summary_truncated_fields?: readonly string[];
  readonly origin?: string;
  readonly guidance?: string | null;
  readonly rationale?: string | null;
  readonly from_declared_reach?: boolean;
}

export interface ReviewCoverageGap {
  readonly gap_row_id?: string;
  readonly fact_id?: string | null;
  readonly kind: string;
  readonly subject: string;
  readonly reason: string;
  readonly action?: string | null;
  readonly rule?: string | null;
  readonly evidence_ids?: readonly string[];
}

export interface ReviewComponentBoundary {
  readonly component: string;
  readonly internal_relationships: number | null;
  readonly cross_component_relationships: number | null;
  readonly inbound_grants: number;
  readonly outbound_grants: number;
  readonly outside_view_relationships: number | null;
}

export interface ReviewCounts {
  readonly drawn_relationships: number;
  readonly underlying_sites: number | null;
  readonly omitted_relationships: number;
  readonly unresolved_sites: number | null;
  readonly import_statements?: number | null;
  readonly imported_names?: number | null;
  readonly call_sites?: number | null;
  readonly declared_grants?: number;
  readonly unit: string;
  readonly scope: string;
}

export interface InterfaceImplementation {
  readonly provider: string;
  readonly interface: string;
  readonly operation: string;
  readonly binding: string | null;
  readonly covered_sites: number;
  readonly violation_sites: number;
  readonly definition_id: string | null;
  readonly definition_evidence: "observed" | "unknown";
  readonly source_reference: string | null;
  readonly source_evidence: "reference_published" | "binding_reference" | "unknown";
}

export interface ReviewResponse {
  readonly drilldown?: Partial<Record<"contract_grants" | "findings" | "coverage_gaps" | "known_targets" | "planned_declarations",
    { readonly total: number; readonly returned: number }>>;
  readonly coverage?: {
    complete: boolean | null;
    truncated: boolean | null;
    call_coverage_partial?: boolean | null;
  } | null;
  readonly missing_topology_components?: readonly string[];
  readonly snapshot: string;
  readonly snapshot_id: string;
  readonly verification_mode: string;
  readonly verification_evidence_present: boolean;
  readonly missing_verification_evidence: string | null;
  readonly live_contract_revision: string | null;
  readonly evaluated_contract_revision: string | null;
  readonly source_commit: string | null;
  readonly source_digest: string | null;
  readonly input_freshness: ReviewFreshness;
  readonly freshness: ReviewFreshness;
  readonly stored_integrity: string;
  readonly stored_integrity_reason: string;
  readonly consumer: string;
  readonly provider: string;
  readonly component: string;
  readonly direction: string;
  readonly scope_only: boolean;
  readonly contract_grants: readonly ReviewContractGrant[];
  readonly planned_declarations: readonly ReviewPlannedDeclaration[];
  readonly migration_candidates: readonly ReviewMigrationCandidate[];
  readonly observed_accesses: readonly ReviewObservedAccess[];
  readonly known_targets: readonly string[];
  readonly unresolved_sites: readonly ReviewObservedAccess[];
  readonly findings: readonly ReviewFinding[];
  readonly coverage_gaps: readonly ReviewCoverageGap[];
  readonly import_observations?: number;
  readonly imports_only?: boolean;
  readonly condition_counts: Readonly<Record<ReviewCondition, number>>;
  readonly component_boundary: ReviewComponentBoundary | null;
  readonly counts: ReviewCounts;
  readonly truncated: boolean;
  readonly next_cursor: string | null;
  readonly interface_implementations?: readonly InterfaceImplementation[] | null;
  readonly interface_implementations_total?: number | null;
  readonly interface_operation_status?: "matched" | "not_published" | "unavailable";
}

export interface GroupedFindingRow {
  readonly observed_binding?: string | null;
  readonly consumer: string | null;
  readonly provider: string | null;
  readonly cause: string;
  readonly count: number;
  readonly sample_finding_ids: readonly string[];
  readonly rule_ids: readonly string[];
}

export type RationaleValue = string | {
  readonly text: string;
  readonly untrusted?: boolean;
  readonly truncated?: boolean;
};

export interface GroupedFindingsPage {
  readonly snapshot: string;
  readonly freshness: ReviewFreshness;
  readonly group_by: "pair_cause" | "pair_binding";
  readonly items: readonly GroupedFindingRow[];
  readonly rationales: Readonly<Record<string, RationaleValue>>;
  readonly total: number;
  readonly total_findings: number;
  readonly truncated: boolean;
  readonly next_cursor: string | null;
  readonly kind?: SnapshotKind;
}

export interface CanonicalFindingsPage {
  readonly snapshot: string;
  readonly freshness: ReviewFreshness;
  readonly items: readonly ReviewFinding[];
  readonly rationales: Readonly<Record<string, RationaleValue>>;
  readonly total: number;
  readonly truncated: boolean;
  readonly next_cursor: string | null;
}
