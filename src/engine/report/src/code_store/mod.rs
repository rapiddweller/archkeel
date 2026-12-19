// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer SQLite delta projection (`code_element`, `code_relation`, `code_navigation`,
//! `code_file`, `code_file_gap`, `code_body`, `code_coverage`, `code_superseded_relation`).

use std::collections::BTreeMap;

use archkeel_store::CodeTables;

mod call_upgrade;
mod files;
mod navigation;
mod projection;
mod relations;
mod types;

pub use types::{CodePartInput, CodeProjectGap, CodeStoreContext, DefinitionBodyTarget};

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
