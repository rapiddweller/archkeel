// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Preserve the written calls outside the regular call inventory.

use std::collections::HashSet;

use archkeel_facts::data::CallData;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::CallFact;
use ruff_text_size::TextRange;

use super::super::found::{callee_range, written_name, CodeBodies, Sites};
use super::super::reader::Reader;
use super::super::scope::Uses;
use super::member_scope::record;

pub(super) fn collect(
    reader: &mut Reader<'_, '_>,
    sites: &mut Sites,
    code: Option<&CodeBodies>,
    mut seen: HashSet<TextRange>,
) {
    seen.extend(code.into_iter().flat_map(|code| code.sites.callee_ranges()));
    let module = reader.module;
    for (call, dead) in Uses::all_calls(&module.tree.body) {
        if dead || !callee_range(call).is_some_and(|range| seen.insert(range)) {
            continue;
        }
        let expression = reader.call_expression(call);
        let mut data = CallData::new(
            expression.clone(),
            (ModuleName::new(&module.name), module.name.clone()),
            Status::Unresolved,
            Vec::new(),
        );
        data.source_definition_id = Nullable::Null;
        data.open_name = written_name(call);
        let row = record(
            reader,
            (&module.name, &module.name),
            call,
            (expression, CallFact::Calls(data)),
        );
        sites.record_call(&module.rel, call, row, false);
    }
}
