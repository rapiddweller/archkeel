// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::ResultBinding;
use ruff_python_ast::ExprAttribute;
use ruff_text_size::Ranged;

use super::super::found::Site;
use super::super::reader::Reader;
use super::super::scope::Stored;

pub(super) fn attribute_text(reader: &Reader<'_, '_>, attr: &ExprAttribute) -> String {
    let written = reader.module.source_of(attr).map(str::to_owned);
    written.unwrap_or_else(|| format!("<attr>.{}", attr.attr.as_str()))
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
    (source_id, qualname): (&str, &str),
    node: &impl Ranged,
    (title, data): (String, D),
) -> Site<D> {
    let module = reader.module;
    // The span, not the start: `f()()` and `f()` start at the same place.
    let (start, end) = (node.start().to_usize(), node.end().to_usize());
    let id = stable_id(
        "SITE",
        &[
            Part::Text(source_id),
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
