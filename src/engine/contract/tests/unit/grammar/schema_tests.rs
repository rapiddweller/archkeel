// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The frozen schema and the projection of its fields: the generated grammar equals the frozen file,
//! and every field of the types is projected or held.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::grammar::projection::{Fate, FIELDS};
use crate::grammar::schema::grammar_schema;

/// The sha256 of the canonical JSON of `$defs` and `x-semantic` of the frozen schema.
const FROZEN_GRAMMAR_DIGEST: &str =
    "d02afd28a43fa3512fa99729d825e16291d0887c6fdb358996ae0451d41bbacb";

pub(super) fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .iter()
                .map(|key| {
                    format!(
                        "{}:{}",
                        Value::String((*key).clone()),
                        canonical(&map[*key])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        other => other.to_string(),
    }
}

/// The frozen schema file of the review freeze `068c980f8` with the recorded updates in AD-3405
/// (AD-3423/AD-3426 removals, AD-3431 budget removals, `signature_conformity`, `scan.exclude`, and
/// OD-4 `ChildScan` on `ChildNode`) and explicit ownership (AD-3927) and class reviews (AD-2695), and the optional
/// `ecosystem` of `external_dependency_scope` (#3055). SM22 limits child ownership to its own folder.
/// AD-4557 adds the `selection` unit of `limit`. AD-4114 amendment (#3298) adds `open_fields`.
pub(super) const FROZEN_FILE: &str =
    include_str!("../../../../../../schema/archkeel-contract-6.schema.json");
const FROZEN_FILE_SHA256: &str = "0bc52a59ff65f69fbb0ec27c14eaf9760d6d49e324a860e9393d02e217862c03";

#[test]
fn the_generated_schema_is_the_frozen_grammar() {
    assert_eq!(
        format!("{:x}", Sha256::digest(FROZEN_FILE.as_bytes())),
        FROZEN_FILE_SHA256
    );
    let frozen: Value = serde_json::from_str(FROZEN_FILE).expect("the frozen file is JSON");
    let schema = grammar_schema().expect("the schema is generated");
    let grammar = json!({"$defs": schema["$defs"], "x-semantic": schema["x-semantic"]});
    let digest = format!("{:x}", Sha256::digest(canonical(&grammar).as_bytes()));
    assert_eq!(digest, FROZEN_GRAMMAR_DIGEST);
    // The definitions, the semantic rules and the entry are the frozen ones, value for value.
    for key in [
        "$defs",
        "x-semantic",
        "$schema",
        "$ref",
        "$id",
        "title",
        "description",
    ] {
        assert_eq!(schema[key], frozen[key], "top-level key {key}");
    }
    let mut frozen_keys: Vec<&String> = frozen.as_object().expect("an object").keys().collect();
    frozen_keys.sort();
    assert_eq!(
        frozen_keys,
        [
            "$defs",
            "$id",
            "$ref",
            "$schema",
            "description",
            "title",
            "x-generated",
            "x-semantic"
        ]
    );
    // `x-generated`: the tool and the list of definitions (the three entry points are not listed).
    let mut generated: Vec<String> = schema["$defs"]
        .as_object()
        .expect("defs")
        .keys()
        .cloned()
        .collect();
    generated.retain(|name| !["ChildNode", "RootNode", "LayoutFile"].contains(&name.as_str()));
    generated.sort();
    assert_eq!(frozen["x-generated"]["tool"], "schemars =1.2.3");
    assert_eq!(frozen["x-generated"]["from"], schema["x-generated"]["from"]);
    assert_eq!(frozen["x-generated"]["defs"], json!(generated));
}

/// The fields of the generated schema that `table` does not list, and the entries that name no field.
fn unmapped(schema: &serde_json::Value, table: &[(&str, Fate)]) -> Vec<String> {
    fn properties(value: &serde_json::Value, out: &mut Vec<String>) {
        if let Some(found) = value
            .get("properties")
            .and_then(serde_json::Value::as_object)
        {
            out.extend(found.keys().cloned());
        }
        for key in ["oneOf", "anyOf", "allOf"] {
            for inner in value
                .get(key)
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
            {
                properties(inner, out);
            }
        }
    }
    let mut fields = std::collections::BTreeSet::new();
    for (name, def) in schema["$defs"].as_object().into_iter().flatten() {
        if name.starts_with("NodeDocument") {
            continue; // the existing rule and declaration definitions: the projection reads them whole
        }
        let mut found = Vec::new();
        properties(def, &mut found);
        fields.extend(found.into_iter().map(|field| format!("{name}.{field}")));
    }
    let listed: std::collections::BTreeSet<String> =
        table.iter().map(|(name, _)| (*name).to_owned()).collect();
    let missing = fields
        .difference(&listed)
        .map(|field| format!("unmapped field {field}"));
    let stale = listed
        .difference(&fields)
        .map(|field| format!("entry for no field {field}"));
    missing.chain(stale).collect()
}

#[test]
fn every_field_of_the_types_is_projected_or_held() {
    let schema = grammar_schema().expect("the schema is generated");
    assert_eq!(unmapped(&schema, FIELDS), Vec::<String>::new());
}

#[test]
fn mutation_a_field_without_an_entry_fails_the_control() {
    let schema = grammar_schema().expect("the schema is generated");
    let without: Vec<(&str, Fate)> = FIELDS
        .iter()
        .filter(|(name, _)| *name != "Operation.async")
        .copied()
        .collect();
    assert_eq!(
        unmapped(&schema, &without),
        ["unmapped field Operation.async"]
    );
    let mut grown = schema.clone();
    grown["$defs"]["Operation"]["properties"]["timeout"] = json!({"type": "integer"});
    assert_eq!(
        unmapped(&grown, FIELDS),
        ["unmapped field Operation.timeout"]
    );
    let stale: Vec<(&str, Fate)> = FIELDS
        .iter()
        .copied()
        .chain([("Operation.gone", Fate::Projected)])
        .collect();
    assert_eq!(
        unmapped(&schema, &stale),
        ["entry for no field Operation.gone"]
    );
}
