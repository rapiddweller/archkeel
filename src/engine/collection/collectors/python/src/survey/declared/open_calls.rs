// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Preserve the written calls and attribute reads outside the regular site inventory.

use std::collections::HashSet;

use archkeel_facts::data::{CallData, ReferenceData};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{ReferenceContext, Status, Use};
use ruff_text_size::{Ranged, TextRange};

use super::super::found::{callee_range, written_name, CodeBodies, Sites};
use super::super::reader::Reader;
use super::super::scope::Uses;
use super::attribute_text;
use super::site_record::written_site;

pub(super) fn collect(
    reader: &mut Reader<'_, '_>,
    sites: &mut Sites,
    code: Option<&CodeBodies>,
    mut seen: HashSet<TextRange>,
) {
    seen.extend(code.into_iter().flat_map(|code| code.sites.callee_ranges()));
    let module = reader.module;
    let scope = || (ModuleName::new(&module.name), module.name.clone());
    let identity = (module.name.as_str(), module.name.as_str());
    let uses = Uses::in_all_scopes(&module.tree.body);
    for (call, dead) in uses.calls {
        if dead || !callee_range(call).is_some_and(|range| seen.insert(range)) {
            continue;
        }
        let expression = reader.call_expression(call);
        let mut data = CallData::new(expression.clone(), scope(), Status::Unresolved, Vec::new());
        data.source_definition_id = Nullable::Null;
        data.open_name = written_name(call);
        let row = written_site(reader, identity, call, (expression, data));
        sites.record_call(&module.rel, call, row, false);
    }
    let functions = uses.functions.into_iter();
    sites
        .functions
        .insert(module.name.clone(), functions.collect());
    let read: HashSet<_> = sites.attribute_ranges().collect();
    for attr in uses.attributes {
        if read.contains(&attr.attr.range()) {
            continue;
        }
        let expression = attribute_text(reader, attr);
        let unresolved = (Status::Unresolved, Use::Attribute);
        let mut data = ReferenceData::new(expression.clone(), scope(), unresolved, Vec::new());
        data.source_definition_id = Nullable::Null;
        data.reference_context = Some(ReferenceContext::Value);
        let row = written_site(reader, identity, attr, (expression, data));
        sites.record_attribute(&module.rel, &attr.attr, row);
    }
}
