// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the integrity of the Rust producer's source claims without resolving source again.

use std::collections::HashMap;

use archkeel_facts::envelope::{Evidence, Facts};
use archkeel_facts::nested::{CallOperation, WrittenCallTarget};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{MethodKind, Status};
use archkeel_facts::{CallFact, CommonData, Record, Section, SymbolFact};
use archkeel_source::SourceTree;

use crate::builder::call_span_id;
use crate::calls::{call_id, operation_matches};
use crate::site::call_line_matches;

mod index;
mod signature_shapes;
mod signature_sites;
use index::{owns_file, EvidenceIndex, Files};
use signature_shapes::Symbols;

/// Live inputs used to validate Rust call witnesses. Replay supplies no live scan.
pub struct LiveScan<'a> {
    /// Root of the source tree that provided the observations.
    pub root: &'a str,
    /// Whether test files were excluded from the selected scope.
    pub exclude_tests: bool,
    /// Whether collection included the code index.
    pub code_index: bool,
}

/// Check the Rust producer's signature claims and direct-call witnesses.
pub fn check(facts: &Facts, scanned: Option<LiveScan<'_>>) -> Result<(), String> {
    let evidence: EvidenceIndex<'_> = facts.evidence.iter().map(|site| (&site.id, site)).collect();
    let mut files = Files::new();
    for file in &facts.files {
        files
            .entry(file.module.as_str())
            .or_default()
            .insert(file.rel_path.as_str());
    }
    let rows = facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten();
    let symbols: Symbols<'_> = rows.clone().map(|row| (row.fact_id(), row)).collect();
    for row in rows {
        let valid_sites = match row.payload() {
            SymbolFact::Function(call) | SymbolFact::Method(call) => {
                let definition = row
                    .evidence_ids
                    .first()
                    .and_then(|id| evidence.get(id))
                    .copied();
                signature_sites::check(call, definition, &evidence, &files)
            }
            _ => true,
        };
        if !valid_sites || !signature_shapes::check(row.payload(), &symbols) {
            return Err(format!(
                "invalid Rust signature claim: {}",
                row.fact_id().as_str()
            ));
        }
    }
    direct_calls(facts, &evidence, &files, &symbols, scanned)
}

type CallCitations<'a> = (
    &'a Record<CallFact>,
    &'a Evidence,
    &'a Evidence,
    CallOperation,
);

fn direct_calls(
    facts: &Facts,
    evidence: &EvidenceIndex<'_>,
    files: &Files<'_>,
    symbols: &Symbols<'_>,
    scanned: Option<LiveScan<'_>>,
) -> Result<(), String> {
    if facts
        .direct_calls
        .as_ref()
        .is_some_and(|links| !links.is_empty())
    {
        return Err("Rust call witnesses need written operation evidence".to_owned());
    }
    let mut citations: HashMap<&str, Vec<CallCitations<'_>>> = HashMap::new();
    for row in facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .flatten()
    {
        let Some(target) = &row.payload().data().written_target else {
            continue;
        };
        if !call_matches(row, target, symbols, evidence, files) {
            return Err(format!(
                "invalid Rust direct-call witness: {}",
                row.fact_id().as_str()
            ));
        }
        if scanned.is_some() {
            let anchor = evidence[&row.evidence_ids[0]];
            let operation = evidence[&row.evidence_ids[1]];
            citations.entry(anchor.file.as_str()).or_default().push((
                row,
                anchor,
                operation,
                target.operation,
            ));
        }
    }
    match scanned {
        Some(scanned) if !citations.is_empty() => check_source_lines(facts, scanned, &citations),
        _ => Ok(()),
    }
}

fn check_source_lines(
    facts: &Facts,
    scan: LiveScan<'_>,
    citations: &HashMap<&str, Vec<CallCitations<'_>>>,
) -> Result<(), String> {
    let mut source_tree = SourceTree::open_root(scan.root)?;
    let inputs: HashMap<_, _> = facts
        .inputs
        .iter()
        .map(|input| (input.path.as_str(), input.digest.as_str()))
        .collect();
    for (&path, sites) in citations {
        let text = crate::source::read_text(&mut source_tree, path)?;
        let expected = inputs
            .get(path)
            .ok_or("call source needs an input digest")?;
        if source_tree.input_digest(path) != Some(*expected) {
            return Err(format!("Rust call source digest changed: {path}"));
        }
        let lines: Vec<_> = text.split('\n').collect();
        let calls = crate::scan::written_calls(&text, &lines, scan.exclude_tests, scan.code_index)?;
        let positions: HashMap<_, _> = calls
            .iter()
            .filter(|call| call.reason.is_none())
            .filter_map(|call| {
                let callee = call.callee.as_ref()?;
                let kind = if call.self_method.is_some() {
                    CallOperation::SelfReceiver
                } else {
                    CallOperation::FunctionPath
                };
                Some(((call.site.line, call.site.column), (call, callee, kind)))
            })
            .collect();
        for &(row, site, operation, kind) in sites {
            let actual = usize::try_from(site.line)
                .ok()
                .and_then(|line| line.checked_sub(1))
                .and_then(|line| lines.get(line));
            if actual.copied() != Some(site.excerpt.as_str()) {
                return Err(format!("Rust call source differs at {path}:{}", site.line));
            }
            let matched =
                positions
                    .get(&(site.line, site.column))
                    .is_some_and(|(call, callee, syntax)| {
                        *syntax == kind
                            && row.fact_id()
                                == &call_id(row.payload().data().source_module.as_str(), path, call)
                            && callee.line == operation.line
                            && callee.end_line == operation.end_line
                            && callee.column == operation.column
                            && callee.excerpt == operation.excerpt
                    });
            if !matched {
                return Err(format!(
                    "Rust call has no matching syntax at {path}:{}",
                    site.line
                ));
            }
        }
    }
    Ok(())
}

fn call_matches(
    row: &Record<CallFact>,
    target: &WrittenCallTarget,
    symbols: &Symbols<'_>,
    evidence: &EvidenceIndex<'_>,
    files: &Files<'_>,
) -> bool {
    let CallFact::Calls(call) = row.payload() else {
        return false;
    };
    let Nullable::Value(source_id) = &call.source_definition_id else {
        return false;
    };
    let (Some(source), Some(target_row)) =
        (symbols.get(source_id), symbols.get(&target.definition_id))
    else {
        return false;
    };
    let (SymbolFact::Function(source_data) | SymbolFact::Method(source_data)) = source.payload()
    else {
        return false;
    };
    let (SymbolFact::Function(declaration) | SymbolFact::Method(declaration)) =
        target_row.payload()
    else {
        return false;
    };
    let [anchor_id, operation_id] = row.evidence_ids.as_slice() else {
        return false;
    };
    let (Some(anchor), Some(operation)) = (evidence.get(anchor_id), evidence.get(operation_id))
    else {
        return false;
    };
    let root = target.source_root.as_str();
    operation_id == &target.expression_evidence_id
        && operation_id.as_str()
            == call_span_id(
                operation,
                row.fact_id(),
                (&target.definition_id, &target.source_root, target.operation),
            )
        && files.get(root).is_some_and(|paths| paths.len() == 1)
        && in_root(root, call.source_module.as_str())
        && in_root(root, declaration.module.as_str())
        && call.source_file.as_deref() == Some(operation.file.as_str())
        && owns_file(files, call.source_module.as_str(), &operation.file)
        && anchored_at_call(operation, anchor, target.operation)
        && operation_matches(
            target.operation,
            &operation.excerpt,
            (&call.expression, &call.source_scope, root),
            &declaration.qualified_name,
        )
        && receiver_matches(target.operation, source.payload(), target_row.payload())
        && source_data.module == call.source_module
        && source_data.qualified_name == call.source_scope
        && declaration.source_binding_unique == Some(true)
        && call.status == Status::Resolved
        && call.candidate_count == 1
        && !call.candidates_truncated
        && call.targets.as_slice() == [declaration.qualified_name.as_str()]
        && call.target_evidence_ids.as_ref() == Some(&target_row.evidence_ids)
        && !target_row.evidence_ids.is_empty()
        && target_row.evidence_ids.iter().all(|id| {
            evidence
                .get(id)
                .is_some_and(|site| owns_file(files, declaration.module.as_str(), &site.file))
        })
}

fn in_root(root: &str, module: &str) -> bool {
    module == root
        || module
            .strip_prefix(root)
            .is_some_and(|tail| tail.starts_with('.'))
}

fn receiver_matches(operation: CallOperation, source: &SymbolFact, target: &SymbolFact) -> bool {
    match (operation, source, target) {
        (CallOperation::FunctionPath, SymbolFact::Function(_), SymbolFact::Function(_)) => true,
        (CallOperation::SelfReceiver, SymbolFact::Method(source), SymbolFact::Method(target)) => {
            source.lexical_parent_id.is_some()
                && source.lexical_parent_id == target.lexical_parent_id
                && source.method_kind == Some(MethodKind::Instance)
                && target.method_kind == Some(MethodKind::Instance)
        }
        _ => false,
    }
}

fn anchored_at_call(operation: &Evidence, anchor: &Evidence, kind: CallOperation) -> bool {
    if operation.file != anchor.file
        || operation.line != anchor.line
        || operation.end_line != anchor.line
        || !call_line_matches(&anchor.excerpt, operation.column, &operation.excerpt)
    {
        return false;
    }
    let end = operation.excerpt.rsplit('\n').next().unwrap_or_default();
    let prefix = match kind {
        CallOperation::FunctionPath => end.strip_suffix('('),
        CallOperation::SelfReceiver => end
            .char_indices()
            .rev()
            .find(|(_, character)| *character == '.' || character.is_whitespace())
            .map_or_else(
                || Some(""),
                |(index, character)| end.get(..index + character.len_utf8()),
            ),
    };
    prefix
        .and_then(|text| i64::try_from(text.chars().count()).ok())
        .and_then(|length| operation.column.checked_add(length))
        == Some(anchor.column)
}
