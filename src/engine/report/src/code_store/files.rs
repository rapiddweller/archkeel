// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer `code_file` and `code_coverage` projection.

use std::collections::BTreeSet;

use archkeel_facts::envelope::CollectionState;
use archkeel_store::{CodeCoverageRow, CodeFileRow};
use serde_json::{Map, Value};

use super::types::{CodePartInput, CodeStoreContext, PartInventoryCounts};
use crate::base_store::location_index::{array_objs, compact_json, is_sha256_hex, opt_text};

pub(crate) fn build_code_files(
    code_parts: &[CodePartInput<'_>],
    exp_maps: &[Map<String, Value>],
    counts: &PartInventoryCounts,
    gapped_paths: &BTreeSet<(Option<String>, String)>,
    context: &CodeStoreContext<'_>,
) -> Vec<CodeFileRow> {
    let mut rows = Vec::new();
    let mut remaining: BTreeSet<String> = context.file_digests.keys().cloned().collect();

    for (part_in, exp_obj) in code_parts.iter().zip(exp_maps) {
        let scope = opt_text(exp_obj.get("part"));
        let lang = opt_text(exp_obj.get("language"));
        let observed: BTreeSet<String> = array_objs(exp_obj.get("files"))
            .into_iter()
            .filter_map(|f| opt_text(f.get("path")))
            .collect();
        let selected: BTreeSet<String> = part_in
            .facts
            .map(|f| f.coverage.selected_files.iter().cloned().collect())
            .unwrap_or_default();
        let states = part_in.facts.and_then(|f| f.coverage.scope_states);
        let state_source = states.map(|s| state_word(s.source).to_owned());
        let state_calls = states.map(|s| state_word(s.source_calls).to_owned());
        let has_symbols = exp_obj.get("symbols").is_some_and(|v| !v.is_null());
        let has_imports = exp_obj.get("imports").is_some_and(|v| !v.is_null());
        let has_calls = exp_obj.get("calls").is_some_and(|v| !v.is_null());

        let all_paths: BTreeSet<String> = observed.union(&selected).cloned().collect();
        for path in all_paths {
            remaining.remove(&path);
            let (defs, tests) = counts
                .definitions
                .get(&(scope.clone(), path.clone()))
                .copied()
                .unwrap_or((0, 0));
            let (imps, calls, unlinked) = counts
                .relations
                .get(&(scope.clone(), path.clone()))
                .copied()
                .unwrap_or((0, 0, 0));
            let raw_digest = context.file_digests.get(&path).map(String::as_str);
            let (status, reason) = classify_part_file(
                raw_digest,
                state_source.as_deref(),
                state_calls.as_deref(),
                observed.contains(&path),
                gapped_paths.contains(&(scope.clone(), path.clone())),
                unlinked,
                has_symbols && has_imports && has_calls,
            );
            rows.push(CodeFileRow {
                path,
                part: scope.clone(),
                language: lang.clone(),
                digest: raw_digest.filter(|d| is_sha256_hex(d)).map(str::to_owned),
                status: status.to_owned(),
                reason: reason.map(str::to_owned),
                source_state: state_source.clone(),
                source_calls_state: state_calls.clone(),
                definitions: has_symbols.then_some(defs),
                tests: has_symbols.then_some(tests),
                imports: has_imports.then_some(imps),
                calls: has_calls.then_some(calls),
                unlinked_calls: has_calls.then_some(unlinked),
            });
        }
    }

    let selection_known = !code_parts.is_empty() && code_parts.iter().all(|p| p.facts.is_some());
    for path in remaining {
        let raw_digest = context.file_digests.get(&path).map(String::as_str);
        let (status, reason) = if raw_digest == Some("missing") {
            ("missing", Some("absent_at_scan"))
        } else if !raw_digest.is_some_and(is_sha256_hex) {
            ("excluded", Some("not_regular"))
        } else if selection_known {
            ("excluded", Some("not_selected"))
        } else {
            ("unknown", Some("no_file_observation"))
        };
        rows.push(CodeFileRow {
            path,
            part: None,
            language: None,
            digest: raw_digest.filter(|d| is_sha256_hex(d)).map(str::to_owned),
            status: status.to_owned(),
            reason: reason.map(str::to_owned),
            ..CodeFileRow::default()
        });
    }
    rows
}

fn classify_part_file(
    raw_digest: Option<&str>,
    state_source: Option<&str>,
    state_calls: Option<&str>,
    is_observed: bool,
    is_gapped: bool,
    unlinked_calls: i64,
    complete_inventory: bool,
) -> (&'static str, Option<&'static str>) {
    if raw_digest == Some("missing") {
        ("missing", Some("absent_at_scan"))
    } else if state_source == Some("unsupported") {
        ("unsupported", Some("unsupported_source"))
    } else if !is_observed {
        ("unknown", Some("no_file_observation"))
    } else if !raw_digest.is_some_and(is_sha256_hex) {
        ("unknown", Some("no_snapshot_digest"))
    } else if is_gapped {
        ("partial", Some("collection_gap"))
    } else if unlinked_calls > 0 {
        ("partial", Some("unlinked_calls"))
    } else if !complete_inventory {
        ("unknown", Some("incomplete_inventory"))
    } else if state_source.is_none() || state_calls.is_none() {
        ("unknown", Some("missing_part_coverage"))
    } else if state_source != Some("complete") || state_calls != Some("complete") {
        ("partial", Some("part_coverage_incomplete"))
    } else {
        ("indexed", None)
    }
}

pub(crate) fn build_code_coverage(
    code_parts: &[CodePartInput<'_>],
    counts: &PartInventoryCounts,
) -> Result<CodeCoverageRow, String> {
    let partial = code_parts.is_empty()
        || code_parts.iter().any(|p| {
            p.facts
                .and_then(|f| f.coverage.scope_states)
                .is_none_or(|s| s.source_calls != CollectionState::Complete)
        });
    let mut limitations = Vec::new();
    for part in code_parts {
        if let Some(facts) = part.facts {
            limitations.extend(facts.coverage.source_call_limitations.iter().cloned());
        }
    }
    let limitations_json = (!limitations.is_empty())
        .then(|| compact_json(&limitations))
        .transpose()?;
    Ok(CodeCoverageRow {
        test_definitions: counts.test_definitions,
        unlinked_calls: counts.unlinked_calls,
        source_candidates: counts.source_candidates,
        statically_resolved_calls: counts.statically_resolved_calls,
        call_coverage_partial: partial,
        call_coverage_limitations_json: limitations_json,
    })
}

fn state_word(state: CollectionState) -> &'static str {
    match state {
        CollectionState::NotRequested => "not_requested",
        CollectionState::Unsupported => "unsupported",
        CollectionState::Partial => "partial",
        CollectionState::Complete => "complete",
    }
}
