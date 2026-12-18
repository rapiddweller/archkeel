// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer call projection and navigation candidate upgrade helpers.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::navigation::UpgradedCallLink;
use crate::base_store::location_index::{opt_text, record_key, text_or};
use crate::base_store::metrics::{resolve_module_endpoint, BuiltGraphContext};

const CODE_CALL_FIELDS: &[&str] = &[
    "id",
    "source_definition_id",
    "source_module",
    "source_file",
    "target_definition_id",
    "expression",
    "reason",
    "targets",
    "status",
    "evidence_ids",
];

pub(super) fn project_code_call(
    data: &Map<String, Value>,
    scope: Option<&str>,
    is_ts: bool,
    links: &BTreeMap<String, UpgradedCallLink>,
    locations: &Map<String, Value>,
    ctx: &BuiltGraphContext,
) -> Result<(Map<String, Value>, bool), String> {
    let mut row = Map::new();
    for field in CODE_CALL_FIELDS {
        if let Some(val) = data.get(*field) {
            row.insert((*field).to_owned(), val.clone());
        }
    }
    let has_target_def = row
        .get("target_definition_id")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    let has_source_def = row
        .get("source_definition_id")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());

    let mut upgraded = apply_ts_compiler_signature(&mut row, is_ts, has_target_def);
    if apply_navigation_link(&mut row, links, has_source_def, has_target_def) {
        upgraded = true;
    }

    let origin = match opt_text(row.get("source_definition_id")).filter(|s| !s.is_empty()) {
        Some(def_id) => Some(record_key("definition", &def_id, scope)?),
        None => resolve_module_endpoint(
            &text_or(row.get("source_module"), ""),
            scope,
            row.get("source_file"),
            &ctx.module_fact_ids,
        )?,
    };
    let target = opt_text(row.get("target_definition_id"))
        .filter(|s| !s.is_empty())
        .map(|def_id| record_key("definition", &def_id, scope))
        .transpose()?;
    let status = text_or(row.get("status"), "");
    let resolution = if target.is_none() && status == "resolved" {
        "unresolved".to_owned()
    } else {
        status
    };
    let evidence = fact_locations(&row, locations);
    row.insert(
        "fact_id".to_owned(),
        row.get("id").cloned().unwrap_or(Value::Null),
    );
    row.insert(
        "part".to_owned(),
        scope.map_or(Value::Null, |s| Value::String(s.to_owned())),
    );
    row.insert(
        "source".to_owned(),
        origin.map_or(Value::Null, Value::String),
    );
    row.insert(
        "target".to_owned(),
        target.map_or(Value::Null, Value::String),
    );
    row.insert("kind".to_owned(), Value::String("call".to_owned()));
    row.insert(
        "candidates".to_owned(),
        row.get("targets")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new())),
    );
    row.insert("resolution".to_owned(), Value::String(resolution));
    row.insert("evidence".to_owned(), Value::Array(evidence));
    Ok((row, upgraded))
}

pub(super) fn fact_locations(
    record: &Map<String, Value>,
    locations: &Map<String, Value>,
) -> Vec<Value> {
    let Some(ids) = record.get("evidence_ids").and_then(Value::as_array) else {
        return Vec::new();
    };
    ids.iter()
        .filter_map(Value::as_str)
        .filter_map(|id| locations.get(id).cloned())
        .collect()
}

fn apply_ts_compiler_signature(
    row: &mut Map<String, Value>,
    is_ts: bool,
    has_target_def: bool,
) -> bool {
    if !is_ts
        || !has_target_def
        || row.get("status").and_then(Value::as_str) != Some("partially_resolved")
    {
        return false;
    }
    row.insert(
        "status".to_owned(),
        Value::String("source_candidate".to_owned()),
    );
    row.insert(
        "binding".to_owned(),
        json!({ "kind": "compiler_signature" }),
    );
    if row
        .get("reason")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        row.insert(
            "reason".to_owned(),
            Value::String("The compiler signature does not prove a runtime callee.".to_owned()),
        );
    }
    true
}

fn apply_navigation_link(
    row: &mut Map<String, Value>,
    links: &BTreeMap<String, UpgradedCallLink>,
    has_source_def: bool,
    has_target_def: bool,
) -> bool {
    if has_target_def || !has_source_def {
        return false;
    }
    let Some(link) = row
        .get("id")
        .and_then(Value::as_str)
        .and_then(|call_id| links.get(call_id))
    else {
        return false;
    };
    let Some(first_ev) = link.evidence_ids.first().map(String::as_str) else {
        return false;
    };
    let call_has_first = row
        .get("evidence_ids")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(first_ev)));
    if !call_has_first {
        return false;
    }
    row.insert(
        "target_definition_id".to_owned(),
        Value::String(link.target_definition_id.clone()),
    );
    row.insert(
        "status".to_owned(),
        Value::String("source_candidate".to_owned()),
    );
    row.insert("binding".to_owned(), link.binding.clone());
    row.insert(
        "evidence_ids".to_owned(),
        Value::Array(
            link.evidence_ids
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    true
}
