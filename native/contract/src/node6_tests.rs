// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The marker-6 reader: one valid case, and one targeted negative control for each guarantee of the
//! frozen grammar (`GRAMMAR-FREEZE.md`, review branch `review/contract-minimal`).

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::ErrorKind;
use crate::node6_parse::{parse_layout6, parse_node6, Node6};
use crate::node6_schema::node6_schema;

/// The sha256 of the canonical JSON of `$defs` and `x-semantic` of the frozen schema.
const FROZEN_GRAMMAR_DIGEST: &str =
    "48dfee249c87c6867a28b39a3e8b239c32b21862b13bfe2d9041ffd08fa1f17d";

fn rule() -> Value {
    json!({"id": "REQ", "kind": "complete_requires", "rationale": "Use only where granted.", "provenance": ["README.md"], "decided_by": "architect"})
}

fn child() -> Value {
    json!({
        "schema": "archkeel-contract-6", "id": "eval", "responsibilities": ["Decide."],
        "provides": [{"id": "verification", "operations": [{
            "name": "decide_system", "async": false,
            "signature": {"parameters": [{"name": "parts", "type": {"list": {"optional": "text"}}, "omittable": true}], "returns": "Outcome"},
            "errors": ["Failure"]}]}],
        "types": [{"kind": "record", "name": "Outcome", "fields": [{"name": "status", "type": "text"}]},
                  {"kind": "opaque", "name": "Failure"}],
        "requires": [{"component": "model", "rationale": "Read the model.", "through": [], "obligation": "required"}]
    })
}

fn root() -> Value {
    json!({"schema": "archkeel-contract-6", "id": "archkeel", "responsibilities": ["Check."],
           "scan": {"language": "rust", "roots": ["native"], "namespace": ""}, "rules": [rule()], "declarations": {}})
}

fn read_child(value: &Value) -> Result<Node6, crate::ParseError> {
    parse_node6(value.to_string().as_bytes(), false)
}

fn refused_child(edit: impl FnOnce(&mut Value)) -> crate::ParseError {
    let mut value = child();
    edit(&mut value);
    read_child(&value).expect_err("the edited node must be refused")
}

#[test]
fn a_valid_child_and_a_valid_root_are_read() {
    assert!(matches!(read_child(&child()), Ok(Node6::Child(_))));
    assert!(matches!(
        parse_node6(root().to_string().as_bytes(), true),
        Ok(Node6::Root(_))
    ));
    assert!(parse_layout6(
        json!({"schema": "archkeel-layout-1", "positions": [{"id": "core", "x": 1.0, "y": 2.0}]})
            .to_string()
            .as_bytes()
    )
    .is_ok());
}

#[test]
fn another_marker_is_a_wrong_generation() {
    let error = refused_child(|v| v["schema"] = json!("archkeel-contract-5"));
    assert_eq!(error.kind, ErrorKind::Version);
}

#[test]
fn a_grant_needs_through_and_it_has_no_default() {
    let error = refused_child(|v| {
        v["requires"][0]
            .as_object_mut()
            .map(|grant| grant.remove("through"));
    });
    assert!(error.message.contains("through"), "{}", error.message);
}

#[test]
fn a_key_that_is_derived_or_removed_is_refused() {
    for key in [
        "path",
        "parent",
        "public",
        "packages",
        "planned",
        "required_interfaces",
        "presentation",
    ] {
        refused_child(|v| v[key] = json!([]));
    }
}

#[test]
fn null_is_not_a_value() {
    refused_child(|v| v["layer"] = Value::Null);
}

#[test]
fn the_text_and_name_predicates_of_the_grammar_apply() {
    refused_child(|v| v["id"] = json!("Eval"));
    refused_child(|v| v["responsibilities"] = json!(["\u{1c}"]));
    refused_child(|v| v["responsibilities"] = json!(["a", "a"]));
    refused_child(|v| v["provides"][0]["operations"][0]["name"] = json!("decide-system"));
    refused_child(|v| v["requires"][0]["through"] = json!(["decide_system"]));
}

#[test]
fn a_type_is_a_closed_form_and_a_signature_has_both_keys() {
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]["parameters"][0]["type"] =
            json!("Option<&Model>")
    });
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]["parameters"][0]["type"] =
            json!({"set": "text"})
    });
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]
            .as_object_mut()
            .map(|s| s.remove("returns"));
    });
}

#[test]
fn omittable_is_a_boolean_and_a_variant_field_has_a_type() {
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]["parameters"][0]["omittable"] = json!("yes")
    });
    refused_child(|v| {
        v["types"] = json!([{"kind": "enumeration", "name": "Scope", "values": ["Complete", {"name": "Open", "fields": [{"name": "value"}]}]}]);
    });
}

#[test]
fn a_binding_names_an_item_and_never_a_module_path() {
    refused_child(|v| {
        v["provides"][0]["operations"][0]["binding"] = json!("native.archkeel_eval.sides")
    });
    assert!(read_child(&{
        let mut ok = child();
        ok["provides"][0]["operations"][0]["binding"] = json!("native.archkeel_eval:decide_system");
        ok
    })
    .is_ok());
}

#[test]
fn only_the_root_holds_scan_rules_and_declarations() {
    refused_child(|v| v["scan"] = json!({"language": "rust", "roots": ["x"], "namespace": "x"}));
    refused_child(|v| v["rules"] = json!([]));
    refused_child(|v| v["declarations"] = json!({}));
}

#[test]
fn the_root_scan_root_must_be_a_safe_path_and_an_empty_namespace_is_accepted() {
    let mut value = root();
    assert!(parse_node6(value.to_string().as_bytes(), true).is_ok());
    value["scan"]["roots"] = json!(["native/"]);
    assert!(parse_node6(value.to_string().as_bytes(), true).is_err());
}

#[test]
fn the_rules_are_the_existing_typed_catalog() {
    for edit in [
        |v: &mut Value| {
            v["rules"][0]
                .as_object_mut()
                .map(|r| r.remove("provenance"))
                .map(drop)
                .unwrap_or_default()
        },
        |v: &mut Value| v["rules"][0]["kind"] = json!("no_such_kind"),
        |v: &mut Value| v["rules"][0]["extra"] = json!(1),
    ] {
        let mut value = root();
        edit(&mut value);
        assert!(
            parse_node6(value.to_string().as_bytes(), true).is_err(),
            "{value}"
        );
    }
    let mut value = root();
    value["declarations"] = json!({"no_such_declaration": []});
    assert!(parse_node6(value.to_string().as_bytes(), true).is_err());
}

#[test]
fn a_layout_file_holds_positions_only() {
    let layout = json!({"schema": "archkeel-layout-1", "positions": [], "requires": []});
    assert!(parse_layout6(layout.to_string().as_bytes()).is_err());
}

fn canonical(value: &Value) -> String {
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

#[test]
fn the_generated_schema_is_the_frozen_grammar() {
    let schema = node6_schema().expect("the schema is generated");
    let digest = format!("{:x}", Sha256::digest(canonical(&schema).as_bytes()));
    assert_eq!(digest, FROZEN_GRAMMAR_DIGEST);
}

/// The contracts whose rules the marker-6 reader must read to the same typed values as the flat reader.
const FLAT_CONTRACTS: [&str; 10] = [
    "native/architecture-contract.json",
    "studio/architecture-contract.json",
    "docs/architecture/target/shell-contract.json",
    "docs/architecture/target/browser-contract.json",
    "fixtures/F-architecture/architecture-contract.json",
    "fixtures/G-dart/architecture-contract.json",
    "fixtures/H-typescript/architecture-contract.json",
    "fixtures/python-newer-syntax-demo/docs/architecture/architecture-contract.json",
    "fixtures/Q-approved-window/architecture-contract.json",
    "fixtures/M-review-workflow/architecture-contract.json",
];

/// The 13 rule kinds keep their meaning: the same rule objects give the same typed rules. Each contract
/// is read once for each kind that it holds, so a retired kind in the same file cannot hide a kept one.
#[test]
fn the_rules_of_the_flat_contracts_read_to_the_same_typed_values() {
    let mut kinds = std::collections::BTreeSet::new();
    let (mut equal, mut refused_by_flat) = (0, 0);
    for path in FLAT_CONTRACTS {
        let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&full).expect("the flat contract exists");
        let document: Value = serde_json::from_slice(&bytes).expect("the flat contract is JSON");
        let all = document["rules"].as_array().cloned().unwrap_or_default();
        let held: std::collections::BTreeSet<String> = all
            .iter()
            .filter_map(|rule| rule["kind"].as_str().map(str::to_owned))
            .collect();
        for kind in held {
            let mut flat_document = document.clone();
            flat_document["rules"] = Value::Array(
                all.iter()
                    .filter(|rule| rule["kind"] == kind.as_str())
                    .cloned()
                    .collect(),
            );
            let Ok(crate::ParsedContract::Complete(flat)) =
                crate::parse(flat_document.to_string().as_bytes())
            else {
                refused_by_flat += 1; // a retired kind, or a contract that mounts inside contracts
                continue;
            };
            let mut node = root();
            node["rules"] = flat_document["rules"].clone();
            let parsed = parse_node6(node.to_string().as_bytes(), true);
            assert!(
                matches!(parsed, Ok(Node6::Root(_))),
                "{path} {kind}: the marker-6 reader refused rules that the flat reader accepts"
            );
            let Ok(Node6::Root(read)) = parsed else {
                continue;
            };
            let rules = read.rules.expect("rules").0;
            assert_eq!(rules.as_slice(), flat.rules(), "{path} {kind}");
            kinds.insert(kind);
            equal += rules.len();
        }
    }
    assert_eq!(
        kinds.len(),
        13,
        "{kinds:?} ({equal} rules equal, {refused_by_flat} kind groups refused by the flat reader)"
    );
}
