// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::ReferenceData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::ResultBinding;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{ReferenceContext, Status, Use};
use ruff_python_ast::{ExprAttribute, ExprContext};
use ruff_text_size::Ranged;

use super::super::found::Site;
use super::super::reader::Reader;
use super::super::scope::Stored;

pub(super) fn attribute_reference(
    reader: &mut Reader<'_, '_>,
    identity: (&str, &str),
    definition: Nullable<FactId>,
    attr: &ExprAttribute,
) -> Site<ReferenceData> {
    let written = reader.module.source_of(attr).map(str::to_owned);
    let text = written.unwrap_or_else(|| format!("<attr>.{}", attr.attr.as_str()));
    let scope = (ModuleName::new(&reader.module.name), identity.1.to_owned());
    let usage = match attr.ctx {
        ExprContext::Store | ExprContext::Del => Use::Write,
        _ => Use::Attribute,
    };
    let mut data = ReferenceData::new(text.clone(), scope, (Status::Unresolved, usage), Vec::new());
    if data.use_ == Use::Write {
        data.open_member = Some(attr.attr.to_string());
    }
    data.source_definition_id = definition;
    data.reference_context = Some(ReferenceContext::Value);
    written_site(reader, identity, attr, (text, data))
}

/// The binding that `name = A()` stores.
pub(super) fn result_binding(
    reader: &mut Reader<'_, '_>,
    source_id: &str,
    item: &Stored<'_>,
) -> ResultBinding {
    let crate::module::Location { line, column, .. } = reader.module.location(item.statement);
    let id = stable_id(
        "BIND",
        &[
            Part::Text(source_id),
            Part::Text(item.name),
            Part::Number(line),
            Part::Number(column),
        ],
    );
    ResultBinding {
        annotation: item.annotation.clone(),
        inferred_type: None,
        definition_contexts: Vec::new(),
        evidence_ids: vec![EvidenceId::new(reader.evidence(item.statement))],
        id: FactId::new(id),
        initializer: item.initializer.clone(),
        name: item.name.to_owned(),
        target_kind: "name".to_owned(),
    }
}

pub(super) fn written_site<D>(
    reader: &mut Reader<'_, '_>,
    (_, qualname): (&str, &str),
    node: &impl Ranged,
    (title, data): (String, D),
) -> Site<D> {
    let module = reader.module;
    // Key on the file and span, not source_id, so base and code agree on nested sites.
    // The span, not the start: `f()()` and `f()` start at the same place.
    let (start, end) = (node.start().to_usize(), node.end().to_usize());
    let id = stable_id(
        "SITE",
        &[
            Part::Text(&module.rel),
            Part::Number(i64::try_from(start).unwrap_or(i64::MAX)),
            Part::Number(i64::try_from(end).unwrap_or(i64::MAX)),
            Part::Text(&title),
        ],
    );
    let mut subjects = vec![qualname.to_owned(), module.name.clone()];
    subjects.sort();
    subjects.dedup();
    Site {
        id: FactId::new(id),
        evidence: EvidenceId::new(reader.evidence(node)),
        data,
        title,
        subjects,
    }
}
