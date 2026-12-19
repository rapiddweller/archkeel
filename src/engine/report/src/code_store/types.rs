// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared Code-layer input, context, target, and inventory count types.

use std::collections::BTreeMap;

use archkeel_facts::envelope::Facts;
use archkeel_store::BaseIndex;

use crate::explorer::ExplorerPart;

/// Project-level failure emitted when a Discovery part could not collect.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeProjectGap {
    /// Optional part identifier.
    pub part: Option<String>,
    /// Deterministic gap fact identifier.
    pub id: String,
    /// Manifest path or subject.
    pub manifest: String,
    /// Human-readable refusal reason.
    pub reason: String,
}

/// Per-part Explorer and Facts input passed to `prepare_code_store` and `collect_definition_body_spans`.
#[derive(Clone, Copy)]
pub struct CodePartInput<'a> {
    /// Part identifier (`None` for single-part scans).
    pub part_id: Option<&'a str>,
    /// Projected Explorer inventory for this part.
    pub explorer: &'a ExplorerPart,
    /// Admitted collector facts for evidence locations, coverage states, and collection gaps.
    pub facts: Option<&'a Facts>,
    /// Optional project-level collection refusal for parts without `facts`.
    pub project_gap: Option<&'a CodeProjectGap>,
}

impl CodePartInput<'_> {
    pub(super) fn scope(&self) -> Option<&str> {
        self.part_id.or(self.explorer.part.as_deref())
    }
}

/// Shared cross-part inputs for projecting a Code-layer store delta.
#[derive(Clone, Copy, Debug)]
pub struct CodeStoreContext<'a> {
    /// Selected repository file digests keyed by POSIX relative path.
    pub file_digests: &'a BTreeMap<String, String>,
    /// SHA-256 hex digests of single-location definition bodies keyed by element ID.
    pub body_digests: &'a BTreeMap<String, String>,
    /// Existing Base-layer IDs and highest `file_id` used to isolate Code-layer deltas and FKs.
    pub base_index: &'a BaseIndex,
    /// Additional standalone project-level failures when Discovery skipped an uncollected part.
    pub project_gaps: &'a [CodeProjectGap],
}

/// Single-location definition line span extracted for `archkeel_runner::definition_body_digests`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefinitionBodyTarget {
    /// Definition element identifier (`definition:...` or `definition@[part, id]`).
    pub id: String,
    /// Repository-relative POSIX path.
    pub path: String,
    /// 1-based inclusive start line.
    pub start_line: usize,
    /// 1-based inclusive end line.
    pub end_line: usize,
}

#[derive(Default)]
pub(crate) struct PartInventoryCounts {
    pub(crate) definitions: BTreeMap<(Option<String>, String), (i64, i64)>,
    pub(crate) relations: BTreeMap<(Option<String>, String), (i64, i64, i64)>,
    pub(crate) test_definitions: i64,
    pub(crate) unlinked_calls: i64,
    pub(crate) source_candidates: i64,
    pub(crate) statically_resolved_calls: i64,
}
