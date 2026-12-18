// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer SQLite delta projection (`code_element`, `code_relation`, `code_navigation`,
//! `code_file`, `code_file_gap`, `code_body`, `code_coverage`, `code_superseded_relation`).

use std::collections::BTreeMap;

use archkeel_facts::envelope::Facts;
use archkeel_store::{BaseDeltaRefs, CodeTables};

use crate::explorer::ExplorerPart;

mod call_upgrade;
mod files;
mod navigation;
mod projection;
mod relations;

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

/// Per-part Explorer and Facts input passed to [`prepare_code_store`] and [`collect_definition_body_spans`].
#[derive(Clone, Copy)]
pub struct CodePartInput<'a> {
    /// Part identifier (`None` for single-part scans).
    pub part_id: Option<&'a str>,
    /// Projected Explorer inventory for this part.
    pub explorer: &'a ExplorerPart,
    /// Admitted collector facts for evidence locations, coverage states, and collection gaps.
    pub facts: Option<&'a Facts>,
    /// Optional project-level failure for this part.
    pub project_gap: Option<&'a CodeProjectGap>,
}

/// Caller-supplied Code-layer inputs passed alongside `&[CodePartInput]` to [`prepare_code_store`].
#[derive(Clone, Copy, Debug)]
pub struct CodeStoreContext<'a> {
    /// Assessed repository file digests (`path -> sha256_hex`) from `archkeel-runner`.
    pub file_digests: &'a BTreeMap<String, String>,
    /// Definition body SHA-256 digests (`definition_key -> sha256_hex`) from `archkeel-runner`.
    pub body_digests: &'a BTreeMap<String, String>,
    /// Existing Base-layer identifiers so `code.*` writes only the delta relative to Base.
    pub base_delta: &'a BaseDeltaRefs,
    /// Additional standalone project failures from Discovery parts that produced no `ExplorerPart`.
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

/// Extract single-location definition spans for body SHA-256 hashing by `archkeel-runner`.
pub fn collect_definition_body_spans(
    code_parts: &[CodePartInput<'_>],
    file_digests: &BTreeMap<String, String>,
) -> Result<Vec<DefinitionBodyTarget>, String> {
    projection::collect_spans(code_parts, file_digests)
}

/// Project Code-layer collector observations, test elements/calls, navigation links, file
/// coverage, body digests, and superseded production call deltas into typed [`CodeTables`].
pub fn prepare_code_store(
    code_parts: &[CodePartInput<'_>],
    context: &CodeStoreContext<'_>,
) -> Result<CodeTables, String> {
    projection::build_code_tables(code_parts, context)
}

#[cfg(test)]
#[path = "../../tests/unit/code_store_tests.rs"]
mod tests;
