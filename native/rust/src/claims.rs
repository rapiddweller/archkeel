// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the integrity of the Rust producer's source claims without resolving source again.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::CallableData;
use archkeel_facts::envelope::{Evidence, Facts};
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::nested::{CallOperation, Parameter, WrittenCallTarget};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{MethodKind, Status};
use archkeel_facts::{CallFact, CommonData, Record, Section, SymbolFact};
use archkeel_snapshot::Snapshot;

use crate::builder::call_span_id;
use crate::calls::{call_id, operation_matches};
use crate::site::{
    call_line_matches, offset, parameter_list_follows, parameter_name, signature_tail,
    signature_text, type_tokens,
};

type EvidenceIndex<'a> = HashMap<&'a EvidenceId, &'a Evidence>;
type Files<'a> = HashMap<&'a str, HashSet<&'a str>>;

/// Check the Rust producer's signature claims and direct-call witnesses.
pub fn check(facts: &Facts, snapshot: Option<(&str, bool)>) -> Result<(), String> {
    let evidence: EvidenceIndex<'_> = facts.evidence.iter().map(|site| (&site.id, site)).collect();
    let mut files = Files::new();
    for file in &facts.files {
        files
            .entry(file.module.as_str())
            .or_default()
            .insert(file.rel_path.as_str());
    }
    for section in &facts.sections {
        let Section::Symbols(rows) = section else {
            continue;
        };
        for row in rows {
            let (SymbolFact::Function(call) | SymbolFact::Method(call)) = &row.data else {
                continue;
            };
            let definition = row
                .evidence_ids
                .first()
                .and_then(|id| evidence.get(id))
                .copied();
            if !signature(call, definition, &evidence, &files) {
                return Err(format!("invalid Rust signature claim: {}", row.id.as_str()));
            }
        }
    }
    direct_calls(facts, &evidence, &files, snapshot)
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
    snapshot: Option<(&str, bool)>,
) -> Result<(), String> {
    if facts
        .direct_calls
        .as_ref()
        .is_some_and(|links| !links.is_empty())
    {
        return Err("Rust call witnesses need written operation evidence".to_owned());
    }
    let symbols: Symbols<'_> = facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .map(|row| (&row.id, row))
        .collect();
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
        let Some(target) = &row.data.data().written_target else {
            continue;
        };
        if !call_matches(row, target, &symbols, evidence, files) {
            return Err(format!(
                "invalid Rust direct-call witness: {}",
                row.id.as_str()
            ));
        }
        if snapshot.is_some() {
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
    match snapshot {
        Some(snapshot) if !citations.is_empty() => check_source_lines(facts, snapshot, &citations),
        _ => Ok(()),
    }
}

fn check_source_lines(
    facts: &Facts,
    (root, exclude_tests): (&str, bool),
    citations: &HashMap<&str, Vec<CallCitations<'_>>>,
) -> Result<(), String> {
    let mut snapshot = Snapshot::open_root(root)?;
    let inputs: HashMap<_, _> = facts
        .inputs
        .iter()
        .map(|input| (input.path.as_str(), input.digest.as_str()))
        .collect();
    for (&path, sites) in citations {
        let text = crate::source::read_text(&mut snapshot, path)?;
        let expected = inputs
            .get(path)
            .ok_or("call source needs an input digest")?;
        if snapshot.input_digest(path) != Some(*expected) {
            return Err(format!("Rust call source digest changed: {path}"));
        }
        let lines: Vec<_> = text.split('\n').collect();
        let calls = crate::scan::written_calls(&text, &lines, exclude_tests)?;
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
                            && row.id == call_id(row.data.data().source_module.as_str(), path, call)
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

type Symbols<'a> = HashMap<&'a archkeel_facts::ids::FactId, &'a Record<SymbolFact>>;

fn call_matches(
    row: &Record<CallFact>,
    target: &WrittenCallTarget,
    symbols: &Symbols<'_>,
    evidence: &EvidenceIndex<'_>,
    files: &Files<'_>,
) -> bool {
    let CallFact::Calls(call) = &row.data else {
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
    let (SymbolFact::Function(source_data) | SymbolFact::Method(source_data)) = &source.data else {
        return false;
    };
    let (SymbolFact::Function(declaration) | SymbolFact::Method(declaration)) = &target_row.data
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
                &row.id,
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
        && receiver_matches(target.operation, &source.data, &target_row.data)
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

fn owns_file(files: &Files<'_>, module: &str, path: &str) -> bool {
    files.get(module).is_some_and(|paths| paths.contains(path))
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

fn signature(
    call: &CallableData,
    definition: Option<&Evidence>,
    evidence: &EvidenceIndex<'_>,
    files: &Files<'_>,
) -> bool {
    if call.returns_shape.is_some() || call.parameters.iter().any(|p| p.shape.is_some()) {
        return false;
    }
    if call.signature_complete != Some(true) {
        return call.signature_evidence_id.is_none()
            && call.parameter_list_evidence_id.is_none()
            && call.returns_evidence_id.is_none()
            && call.returns.is_none()
            && call.parameters.is_empty();
    }
    let (Some(definition), Some(whole), Some(list)) = (
        definition,
        cited(evidence, &call.signature_evidence_id),
        cited(evidence, &call.parameter_list_evidence_id),
    ) else {
        return false;
    };
    let Some(list_start) = span_offset(whole, list) else {
        return false;
    };
    call.source_binding_unique == Some(true)
        && owns_file(files, call.module.as_str(), &whole.file)
        && definition_matches(whole, list_start, definition, &call.name)
        && signature_text(&whole.excerpt, &list.excerpt)
        && parameters_match(list, &call.parameters, evidence)
        && return_matches(whole, (list_start, list.excerpt.len()), call, evidence)
}

fn cited<'a>(evidence: &EvidenceIndex<'a>, id: &Option<EvidenceId>) -> Option<&'a Evidence> {
    evidence.get(id.as_ref()?).copied()
}

fn definition_matches(
    whole: &Evidence,
    list_start: usize,
    definition: &Evidence,
    name: &str,
) -> bool {
    if whole.file != definition.file || definition.end_line > whole.end_line {
        return false;
    }
    let Some(list_open) = list_start.checked_sub(1) else {
        return false;
    };
    offset(
        &whole.excerpt,
        (whole.line, whole.column),
        (definition.line, definition.column),
    )
    .and_then(|start| whole.excerpt.get(start..list_open))
    .and_then(|text| text.strip_prefix("r#").unwrap_or(text).strip_prefix(name))
    .is_some_and(parameter_list_follows)
}

fn parameters_match(
    list: &Evidence,
    parameters: &[Parameter],
    evidence: &EvidenceIndex<'_>,
) -> bool {
    let mut end = 0;
    let mut names = HashSet::new();
    for parameter in parameters {
        let Some(position) = cited(evidence, &parameter.position_evidence_id) else {
            return false;
        };
        let Some(start) = span_offset(list, position) else {
            return false;
        };
        if !names.insert(&parameter.name)
            || !list.excerpt.get(end..start).is_some_and(separators)
            || !parameter_matches(parameter, position, evidence)
        {
            return false;
        }
        end = start + position.excerpt.len();
    }
    list.excerpt.get(end..).is_some_and(separators)
}

fn parameter_matches(
    parameter: &Parameter,
    position: &Evidence,
    evidence: &EvidenceIndex<'_>,
) -> bool {
    match (&parameter.annotation, &parameter.annotation_evidence_id) {
        (Some(text), Some(id)) => {
            let Some(ty) = evidence.get(id) else {
                return false;
            };
            let Some(start) = span_offset(position, ty) else {
                return false;
            };
            let name = position.excerpt[..start]
                .trim_end()
                .strip_suffix(':')
                .map(str::trim_end);
            name.is_some_and(|prefix| parameter_name(prefix, &parameter.name))
                && text == &ty.excerpt
                && type_tokens(text)
                && start + text.len() == position.excerpt.len()
        }
        (None, None) => parameter.name == "self" && receiver(&position.excerpt),
        _ => false,
    }
}

fn receiver(text: &str) -> bool {
    let Some(prefix) = text.strip_suffix("self") else {
        return false;
    };
    let separated = prefix.ends_with(char::is_whitespace);
    let prefix = prefix.trim_end();
    if prefix.is_empty() || (prefix == "mut" && separated) {
        return true;
    }
    let Some(prefix) = prefix.strip_prefix('&') else {
        return false;
    };
    let words = prefix.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        [] => true,
        ["mut"] => separated,
        [lifetime] | [lifetime, "mut"] => {
            separated
                && lifetime.strip_prefix('\'').is_some_and(|name| {
                    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
                })
        }
        _ => false,
    }
}

fn return_matches(
    whole: &Evidence,
    (start, length): (usize, usize),
    call: &CallableData,
    evidence: &EvidenceIndex<'_>,
) -> bool {
    let end = start + length;
    if !whole.excerpt[..start].ends_with('(') || !whole.excerpt[end..].starts_with(')') {
        return false;
    }
    match (&call.returns, &call.returns_evidence_id) {
        (None, None) => signature_tail(&whole.excerpt[end + 1..]),
        (Some(text), Some(id)) => {
            let Some(ty) = evidence.get(id) else {
                return false;
            };
            let Some(start) = span_offset(whole, ty) else {
                return false;
            };
            whole
                .excerpt
                .get(end + 1..start)
                .is_some_and(|prefix| prefix.trim() == "->")
                && text == &ty.excerpt
                && type_tokens(text)
                && signature_tail(&whole.excerpt[start + text.len()..])
        }
        _ => false,
    }
}

fn span_offset(parent: &Evidence, child: &Evidence) -> Option<usize> {
    if parent.file != child.file || child.end_line > parent.end_line {
        return None;
    }
    let lines = i64::try_from(child.excerpt.bytes().filter(|byte| *byte == b'\n').count()).ok()?;
    if child.line.checked_add(lines)? != child.end_line {
        return None;
    }
    let offset = offset(
        &parent.excerpt,
        (parent.line, parent.column),
        (child.line, child.column),
    )?;
    let end = offset.checked_add(child.excerpt.len())?;
    (parent.excerpt.get(offset..end)? == child.excerpt).then_some(offset)
}

fn separators(text: &str) -> bool {
    text.chars().all(|ch| ch == ',' || ch.is_whitespace())
}
