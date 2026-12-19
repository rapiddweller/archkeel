// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed row payloads for verification, window, coverage, and contract-declaration Base tables.

/// Singleton summary row in `verification_summary`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VerificationSummaryRow {
    /// Verdict run kind (`verification` or `target` or `discovery`).
    pub kind: String,
    /// Contract check mode (`system`, `single`, etc.).
    pub mode: String,
    /// Aggregate frame status (`PASS`, `FAIL`, `UNKNOWN`, `CONDITIONAL PASS`).
    pub status: String,
    /// CLI process exit code associated with `status`.
    pub exit_code: i64,
    /// Optional contract scope word.
    pub scope: Option<String>,
    /// Whether the declared scope holds.
    pub scope_holds: Option<bool>,
    /// Optional premise decision summary.
    pub premise: Option<String>,
    /// Optional engineering availability status.
    pub engineering_unavailable: Option<String>,
    /// Count of contract-declared rules.
    pub declared_rules_count: Option<i64>,
    /// Count of built-in hygiene or core rules.
    pub builtin_checks_count: Option<i64>,
    /// Count of rules evaluated.
    pub evaluated_rules_count: Option<i64>,
    /// Count of violated rules.
    pub rules_violated: i64,
    /// Count of unknown rules.
    pub unknown_rules: i64,
    /// Total findings reported.
    pub findings_count: i64,
    /// Total gaps reported.
    pub gaps_count: i64,
    /// Count of passing rules.
    pub count_pass: i64,
    /// Count of failing rules.
    pub count_fail: i64,
    /// Count of unknown rules in verdict view.
    pub count_unknown: i64,
    /// Count of conditionally passing rules.
    pub count_conditional_pass: i64,
    /// Completeness flag for run counts.
    pub complete: Option<bool>,
    /// Truncation flag for run counts.
    pub truncated: Option<bool>,
    /// Optional total count when bounded.
    pub total: Option<i64>,
    /// Observed-only count when bounded.
    pub observed_only: Option<bool>,
    /// JSON list of missing packages, if any.
    pub missing_packages_json: Option<String>,
    /// JSON object storing compact verdict view metadata.
    pub verdict_view_json: Option<String>,
}

/// Row in `rationale`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RationaleRow {
    /// Rule identifier.
    pub rule: String,
    /// Rule rationale text.
    pub text: String,
}

/// Row in `rule_verdict`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuleVerdictRow {
    /// Rule identifier.
    pub id: String,
    /// Rule kind word.
    pub kind: String,
    /// Rule verdict status (`PASS`, `FAIL`, `UNKNOWN`, `CONDITIONAL PASS`).
    pub status: String,
    /// Primary verdict reason string.
    pub reason: Option<String>,
    /// Optional explanation when rule is undecided.
    pub why_undecided: Option<String>,
    /// Optional JSON payload for `fail_from_declared_reach`.
    pub fail_from_declared_reach_json: Option<String>,
    /// Compact JSON payload carrying full rule verdict details.
    pub body_json: String,
}

/// Row in `rule_hold`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuleHoldRow {
    /// Rule identifier.
    pub rule: String,
    /// Zero-based hold index within `rule`.
    pub seq: i64,
    /// Hold cause word.
    pub cause: String,
    /// Optional hold detail string.
    pub detail: Option<String>,
    /// JSON array of gap IDs attached to this hold.
    pub gap_ids_json: String,
    /// Unbounded count of gap IDs before truncation.
    pub gap_ids_total: i64,
}

/// Row in `violation`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ViolationRow {
    /// Unique published finding identifier.
    pub id: String,
    /// Rule identifier owning this violation.
    pub rule: String,
    /// Optional raw finding identifier.
    pub finding_id: Option<String>,
    /// Rule kind word.
    pub kind: Option<String>,
    /// Violation status word.
    pub status: String,
    /// Optional source component identifier.
    pub source_component: Option<String>,
    /// Optional target component identifier.
    pub target_component: Option<String>,
    /// Optional source module or site label.
    pub source: Option<String>,
    /// Optional target module or symbol label.
    pub target: Option<String>,
    /// Violation cause word.
    pub cause: Option<String>,
    /// Observed binding summary string.
    pub observed_binding: Option<String>,
    /// Contract declaration reference string.
    pub contract_declaration: Option<String>,
    /// Primary source location string (`path:line`).
    pub at: Option<String>,
    /// JSON payload carrying remaining finding fields.
    pub body_json: String,
}

/// Row in `gap`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GapRow {
    /// Deterministic gap identifier.
    pub id: String,
    /// Gap kind word.
    pub kind: String,
    /// Optional rule identifier citing this gap.
    pub rule: Option<String>,
    /// Gap subject path, component, or symbol.
    pub subject: String,
    /// Gap reason text.
    pub reason: String,
    /// Optional source location (`path:line`).
    pub at: Option<String>,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// JSON payload carrying remaining gap fields.
    pub body_json: String,
}

/// Resolved source location row in `gap_location`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GapLocationRow {
    /// Gap identifier matching `gap.id`.
    pub gap_id: String,
    /// Zero-based sequence index within `gap_id`.
    pub seq: i64,
    /// Repository-relative file path.
    pub path: String,
    /// 1-based start line number.
    pub line: i64,
    /// Optional 1-based end line number.
    pub end_line: Option<i64>,
    /// Optional 1-based column number.
    pub col: Option<i64>,
}

/// Row in `limitation`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LimitationRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Producer crate or subsystem name.
    pub producer: String,
    /// Limitation cause word.
    pub cause: String,
    /// Producer version string.
    pub producer_version: String,
    /// Human-readable limitation reason.
    pub reason: String,
    /// Optional diagnostic code.
    pub code: Option<String>,
    /// Optional repository-relative file path.
    pub file: Option<String>,
    /// Optional 1-based line number.
    pub line: Option<i64>,
    /// Optional 1-based column number.
    pub col: Option<i64>,
    /// JSON array of evidence IDs.
    pub evidence_ids_json: String,
}

/// Row in `access_conformance`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AccessConformanceRow {
    /// Zero-based sequence identifier.
    pub id: i64,
    /// Rule identifier.
    pub rule: String,
    /// Source component identifier.
    pub source_component: String,
    /// Target component identifier.
    pub target_component: String,
    /// Conformance verdict word.
    pub verdict: String,
    /// Optional fact identifier.
    pub fact_id: Option<String>,
    /// Optional observed binding description.
    pub observed_binding: Option<String>,
    /// Optional contract declaration reference.
    pub contract_declaration: Option<String>,
    /// Optional granted operation name.
    pub granted_operation: Option<String>,
    /// Optional verdict explanation.
    pub reason: Option<String>,
    /// JSON array of evidence records.
    pub evidence_json: String,
}

/// Row in `verification_window`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VerificationWindowRow {
    /// Rule identifier owning this window.
    pub rule: String,
    /// Window identifier.
    pub id: String,
    /// Window kind word.
    pub window_kind: String,
    /// Optional component kind word.
    pub component_kind: Option<String>,
    /// Optional component identifier.
    pub component_id: Option<String>,
    /// Optional primary source file path.
    pub file: Option<String>,
    /// Optional primary 1-based line number.
    pub line: Option<i64>,
    /// Whether this window has an active approval.
    pub approved: bool,
    /// JSON payload carrying full window record.
    pub body_json: String,
}

/// Row in `rule_window`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuleWindowRow {
    /// Rule identifier.
    pub rule: String,
    /// JSON array of window identifiers for this rule.
    pub ids_json: String,
    /// Optional JSON object carrying per-rule window counts and guidance.
    pub body_json: Option<String>,
}

/// Row in `window_pattern`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WindowPatternRow {
    /// Rule identifier.
    pub rule: String,
    /// Zero-based sequence index.
    pub seq: i64,
    /// Optional pattern identifier.
    pub pattern_id: Option<String>,
    /// JSON payload describing the window pattern.
    pub body_json: String,
}

/// Row in `window_inventory`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WindowInventoryRow {
    /// Rule identifier.
    pub rule: String,
    /// JSON payload carrying rule window inventory.
    pub body_json: String,
}

/// Row in `rule_premise`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RulePremiseRow {
    /// Rule identifier.
    pub rule: String,
    /// Zero-based sequence index.
    pub seq: i64,
    /// Optional premise identifier.
    pub premise_id: Option<String>,
    /// Optional premise kind word.
    pub kind: Option<String>,
    /// JSON payload describing the premise.
    pub body_json: String,
}

/// Row in `engineering_observation`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EngineeringObservationRow {
    /// Observation identifier.
    pub id: String,
    /// Rule identifier.
    pub rule: String,
    /// Optional observation effect word.
    pub effect: Option<String>,
    /// Whether observation coverage is complete.
    pub complete: bool,
    /// JSON payload carrying observation details.
    pub body_json: String,
}

/// Row in `rust_indirect_call`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RustIndirectCallRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// Optional site identifier.
    pub site_id: Option<String>,
    /// JSON payload describing the indirect call.
    pub body_json: String,
}

/// Row in `collection_gap`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CollectionGapRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Optional gap identifier.
    pub id: Option<String>,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// Gap kind word.
    pub kind: String,
    /// Gap reason text.
    pub reason: String,
    /// JSON array of evidence entries.
    pub evidence_json: String,
    /// Optional JSON payload for extra fields.
    pub body_json: Option<String>,
}

/// Row in `coverage_part`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CoveragePartRow {
    /// Collector part identifier (`""` for single-part runs).
    pub part: String,
    /// Primary language word.
    pub language: Option<String>,
    /// Git commit SHA at scan time.
    pub built_at_head: Option<String>,
    /// Dirty worktree indicator.
    pub built_dirty: Option<bool>,
    /// Digest of source inputs for this part.
    pub source_digest: Option<String>,
    /// Source coverage state word.
    pub state_source: Option<String>,
    /// Window coverage state word.
    pub state_windows: Option<String>,
    /// Source-calls coverage state word.
    pub state_source_calls: Option<String>,
    /// Indexed source file count.
    pub files_indexed: Option<i64>,
    /// Files with extracted symbols count.
    pub files_with_symbols: Option<i64>,
    /// Files with extracted calls count.
    pub files_with_calls: Option<i64>,
    /// Total symbol count.
    pub symbols_count: Option<i64>,
    /// Total call count.
    pub calls_count: Option<i64>,
    /// Total import count.
    pub imports_count: Option<i64>,
    /// Optional JSON payload for entry points.
    pub entry_points_json: Option<String>,
    /// Optional JSON array of selected repository paths.
    pub selected_files_json: Option<String>,
    /// Optional JSON array of source-call limitations.
    pub source_call_limitations_json: Option<String>,
    /// Total scan input count.
    pub inputs_count: Option<i64>,
    /// Optional JSON array of collection gap IDs.
    pub gap_ids_json: Option<String>,
}

/// Row in `source`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceRow {
    /// Repository-relative source file path.
    pub path: String,
    /// Optional hex file content digest.
    pub digest: Option<String>,
}

/// Row in `contract_revision`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContractRevisionRow {
    /// Contract tree revision digest.
    pub digest: String,
    /// JSON array of contract file entries.
    pub files_json: String,
    /// JSON object of contract rules.
    pub rules_json: String,
    /// Optional JSON object of contract declarations.
    pub declarations_json: Option<String>,
}

/// Row in `declared_layers`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeclaredLayersRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// JSON array of ordered layer names.
    pub layers_json: String,
    /// Optional JSON payload carrying extra layer declaration metadata.
    pub body_json: Option<String>,
}

/// Row in `declared_document`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeclaredDocumentRow {
    /// Provenance document repository-relative path.
    pub path: String,
    /// Optional declaring component identifier.
    pub component_id: Option<String>,
    /// JSON payload describing the declared document.
    pub body_json: String,
}
