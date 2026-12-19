// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed row payloads for Code-layer SQLite tables and the Base index.

use std::collections::{BTreeMap, BTreeSet};

use crate::base_graph_types::{
    ElementRow, LocationRow, RelationEvidenceRow, RelationRow, SourceFileRow,
};

/// Row in `code.code_file`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeFileRow {
    /// Repository-relative POSIX path.
    pub path: String,
    /// Optional system part identifier.
    pub part: Option<String>,
    /// Optional primary language word.
    pub language: Option<String>,
    /// Optional SHA-256 hex digest of the file bytes at scan time.
    pub digest: Option<String>,
    /// Indexing status (`indexed`, `partial`, `unknown`, `missing`, `unsupported`, `excluded`).
    pub status: String,
    /// Optional machine-readable reason code when `status != "indexed"`.
    pub reason: Option<String>,
    /// Source collection state (`complete`, `partial`, `unsupported`, `not_requested`).
    pub source_state: Option<String>,
    /// Source call navigation state (`complete`, `partial`, `unsupported`, `not_requested`).
    pub source_calls_state: Option<String>,
    /// Count of projected definitions anchored in this file.
    pub definitions: Option<i64>,
    /// Count of test definitions anchored in this file.
    pub tests: Option<i64>,
    /// Count of `import_site` relations sourced in this file.
    pub imports: Option<i64>,
    /// Count of `call` relations sourced in this file.
    pub calls: Option<i64>,
    /// Count of unlinked `call` relations sourced in this file.
    pub unlinked_calls: Option<i64>,
}

/// Row in `code.code_file_gap`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeFileGapRow {
    /// Zero-based deterministic sequence key.
    pub seq: i64,
    /// Optional repository-relative path of the gap evidence site.
    pub path: Option<String>,
    /// Optional system part identifier.
    pub part: Option<String>,
    /// Gap kind word.
    pub kind: String,
    /// Human-readable reason text.
    pub reason: String,
    /// Optional 1-based start line.
    pub line: Option<i64>,
    /// Optional 1-based end line.
    pub end_line: Option<i64>,
    /// Optional 1-based start column.
    pub col: Option<i64>,
    /// Optional evidence identifier.
    pub evidence_id: Option<String>,
    /// Optional compact JSON detail object matching legacy `code_file_gap.body`.
    pub body: Option<String>,
}

/// Row in `code.code_body`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeBodyRow {
    /// Definition element identifier (`definition:...` or `definition@[part, id]`).
    pub id: String,
    /// SHA-256 hex digest of the definition source span bytes.
    pub digest: String,
}

/// Row in `code.code_navigation`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeNavigationRow {
    /// Call fact identifier (`call_id`).
    pub call_id: String,
    /// Optional system part identifier.
    pub part: Option<String>,
    /// Target declaration fact identifier.
    pub declaration_id: String,
    /// Binding kind word (`module`, `import`, `star_export`, `constructed`, `receiver`, `analyzer`).
    pub binding_kind: String,
    /// Optional constructor call fact identifier (when `binding_kind == "constructed"`).
    pub constructor_id: Option<String>,
    /// Optional class definition fact identifier (`constructed` or `receiver`).
    pub class_id: Option<String>,
    /// Optional binding import fact identifier (`import` or `star_export`).
    pub import_id: Option<String>,
    /// Optional binding star-export fact identifier (`star_export`).
    pub export_id: Option<String>,
    /// Compact JSON array of evidence identifiers backing this navigation link.
    pub evidence_ids_json: String,
    /// Producer trust word (`linked`, `unverified`, or `ambiguous`).
    pub trust: String,
}

/// Singleton row in `code.code_coverage`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeCoverageRow {
    /// Count of definitions marked `is_test = 1`.
    pub test_definitions: i64,
    /// Count of `call` relations without a `resolved` or `source_candidate` target.
    pub unlinked_calls: i64,
    /// Count of `call` relations upgraded or marked `source_candidate` with a target.
    pub source_candidates: i64,
    /// Calls with one static navigation target, including verified source links.
    pub statically_resolved_calls: i64,
    /// True when any part's `source_calls` state is not `complete`.
    pub call_coverage_partial: bool,
    /// Optional compact JSON array of `source_call_limitations` strings.
    pub call_coverage_limitations_json: Option<String>,
}

/// Typed rows for all Code-layer tables excluding `snapshot_meta`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeTables {
    /// New `source_file` rows referenced by `location` rows absent from Base.
    pub source_file: Vec<SourceFileRow>,
    /// New `location` rows absent from Base (`ref_id` disjoint from Base `main.location`).
    pub location: Vec<LocationRow>,
    /// Rows for `code.code_file`.
    pub code_file: Vec<CodeFileRow>,
    /// Rows for `code.code_file_gap`.
    pub code_file_gap: Vec<CodeFileGapRow>,
    /// Rows for `code.code_body`.
    pub code_body: Vec<CodeBodyRow>,
    /// Delta-only `element` rows (`code.code_element`) absent from Base.
    pub code_element: Vec<ElementRow>,
    /// Delta-only and upgraded `relation` rows (`code.code_relation`).
    pub code_relation: Vec<RelationRow>,
    /// Evidence rows for `code.code_relation` (`code.code_relation_evidence`).
    pub code_relation_evidence: Vec<RelationEvidenceRow>,
    /// Production relation IDs in `main.relation` superseded by `code.code_relation`.
    pub code_superseded_relation: Vec<String>,
    /// Navigation candidate witness rows (`code.code_navigation`).
    pub code_navigation: Vec<CodeNavigationRow>,
    /// Singleton summary row (`code.code_coverage`).
    pub code_coverage: Option<CodeCoverageRow>,
}

/// Identifiers already present in Base when the Code store is built.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BaseIndex {
    /// Element IDs already present in Base `main.element`.
    pub element_ids: BTreeSet<String>,
    /// Relation IDs already present in Base `main.relation`.
    pub relation_ids: BTreeSet<String>,
    /// Base relation ID to resolved target ID. A Code delta never changes Base evidence.
    pub resolved_targets_by_relation: BTreeMap<String, String>,
    /// Mapping from Base `location.ref_id` to `location.loc_id`.
    pub location_ids_by_ref: BTreeMap<String, i64>,
    /// Highest `source_file.file_id` in Base so Code-layer `file_id` values stay disjoint.
    pub max_file_id: i64,
}
