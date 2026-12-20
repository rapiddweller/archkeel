// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate signature, parameter and return spans against their source excerpts.

use std::collections::HashSet;

use archkeel_facts::data::CallableData;
use archkeel_facts::envelope::Evidence;
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::nested::Parameter;

use super::index::{owns_file, EvidenceIndex, Files};
use crate::site::{
    offset, parameter_list_follows, parameter_name, signature_tail, signature_text, type_tokens,
};

pub(super) fn check(
    call: &CallableData,
    definition: Option<&Evidence>,
    evidence: &EvidenceIndex<'_>,
    files: &Files<'_>,
) -> bool {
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
