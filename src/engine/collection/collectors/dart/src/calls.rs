// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Call facts from the written Dart call sites (AD-2883). Each call is unresolved: the survey
//! reads no target, so it claims none.

use std::collections::HashMap;

use crate::import_survey::index::{Index, Owners};
use crate::import_survey::names::Gaps;
use archkeel_facts::data::CallData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, Record, SymbolFact};

/// Why a Dart call has no target.
const NO_RESOLVER: &str = "no Dart call resolver ran";

/// One unresolved call record for each written call of a source with a proven module. A call in
/// a published function or method names it as its source definition; any other call belongs to
/// its module.
pub(crate) fn records(
    index: &Index<'_>,
    owners: &Owners,
    symbols: &[Record<SymbolFact>],
    gaps: &mut Gaps,
) -> Vec<Record<CallFact>> {
    let mut callables = HashMap::<(&str, &str), Option<&FactId>>::new();
    for row in symbols {
        if let SymbolFact::Function(data) | SymbolFact::Method(data) = row.payload() {
            let Some(file) = data.source_file.as_deref() else {
                continue;
            };
            // A part shares its library's module, but a lexical caller is in the same file.
            callables
                .entry((file, data.qualified_name.as_str()))
                .and_modify(|entry| *entry = None)
                .or_insert(Some(row.fact_id()));
        }
    }
    let mut records = Vec::new();
    for (at, calls) in index.calls.iter().enumerate() {
        let Some(library) = crate::symbols::library_of(index, owners, at) else {
            continue;
        };
        let source = &index.sources[at];
        let module = &index.sources[library].module;
        for call in calls {
            let named = std::iter::once(module.as_str())
                .chain(call.scope.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(".");
            let definition = if call.scope.is_empty() {
                None
            } else {
                callables
                    .get(&(source.rel_path.as_str(), named.as_str()))
                    .copied()
                    .flatten()
            };
            let scope = if definition.is_some() {
                named
            } else {
                module.clone()
            };
            let mut data = CallData::new(
                call.expression.clone(),
                (ModuleName::new(module), scope.clone()),
                Status::Unresolved,
                Vec::new(),
            );
            data.source_file = Some(source.rel_path.clone());
            data.source_definition_id =
                definition.map_or(Nullable::Absent, |id| Nullable::Value(id.clone()));
            data.reason = Some(NO_RESOLVER.to_owned());
            let cited = crate::records::cite(&mut gaps.evidence, source, &call.site);
            let id = stable_id(
                "DARTCALL",
                &[
                    Part::Text(&source.rel_path),
                    Part::Number(i64::try_from(call.site.start_byte).unwrap_or(i64::MAX)),
                    Part::Number(i64::try_from(call.site.end_byte).unwrap_or(i64::MAX)),
                ],
            );
            records.push(Record {
                id: FactId::new(id),
                evidence_class: EvidenceClass::Fact,
                area: Area::Source,
                title: format!("Unresolved call to {}", call.expression),
                subjects: vec![scope],
                evidence_ids: vec![EvidenceId::new(cited)],
                fact_ids: Vec::new(),
                data: CallFact::Calls(data),
            });
        }
    }
    records.sort_by(|a, b| a.fact_id().as_str().cmp(b.fact_id().as_str()));
    records
}

#[cfg(test)]
#[path = "../tests/unit/calls_tests.rs"]
mod tests;
