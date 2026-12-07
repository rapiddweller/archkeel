// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The marker-6 reader: one valid case, and one targeted negative control for each guarantee of the
//! frozen grammar (`GRAMMAR-FREEZE.md`, review branch `review/contract-minimal`).

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::ErrorKind;
use crate::node6_bridge::{Fate, FIELDS};
use crate::node6_parse::{parse_layout6, parse_node6, Node6};
use crate::node6_schema::node6_schema;

/// The sha256 of the canonical JSON of `$defs` and `x-semantic` of the frozen schema.
const FROZEN_GRAMMAR_DIGEST: &str =
    "95bfd813386d9a54944868082cff34a47e1a40593af123cacad964c4b7e84bc8";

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

/// The frozen schema file of the review freeze `068c980f8` (`FREEZE-HASHES.txt`, `contract.schema.json`) with the three
/// removals of AD-3423/AD-3426 (`door_reach`, `door`, the premise `rust_type_reach`); each is recorded in AD-3405.
const FROZEN_FILE: &str = include_str!("../../../schema/archkeel-contract-6.schema.json");
const FROZEN_FILE_SHA256: &str = "e51d5f95450e4744053373fd796de062154dceb4a7ae2c0dc00556b1c482b386";

#[test]
fn the_generated_schema_is_the_frozen_grammar() {
    assert_eq!(
        format!("{:x}", Sha256::digest(FROZEN_FILE.as_bytes())),
        FROZEN_FILE_SHA256
    );
    let frozen: Value = serde_json::from_str(FROZEN_FILE).expect("the frozen file is JSON");
    let schema = node6_schema().expect("the schema is generated");
    let grammar = json!({"$defs": schema["$defs"], "x-semantic": schema["x-semantic"]});
    let digest = format!("{:x}", Sha256::digest(canonical(&grammar).as_bytes()));
    assert_eq!(digest, FROZEN_GRAMMAR_DIGEST);
    // The definitions, the semantic rules and the entry are the frozen ones, value for value.
    for key in ["$defs", "x-semantic", "$schema", "$ref"] {
        assert_eq!(schema[key], frozen[key], "top-level key {key}");
    }
    // The top-level keys: only the review text differs (`$id`, `title`, `description`, `x-generated.from`).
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
    assert_eq!(frozen["x-generated"]["defs"], json!(generated));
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

/// The written shape of a typed rule: `kind`, then the fields of `value` and of its `head` at one level.
fn flat_rule(typed: &Value) -> Value {
    let mut flat = typed["value"].as_object().cloned().unwrap_or_default();
    if let Some(Value::Object(head)) = flat.remove("head") {
        flat.extend(head);
    }
    flat.insert("kind".into(), typed["kind"].clone());
    Value::Object(flat)
}

/// Every key and value that `written` states is in `typed`, and an array keeps its order and length.
fn holds(written: &Value, typed: &Value) -> bool {
    match (written, typed) {
        (Value::Object(w), Value::Object(t)) => w
            .iter()
            .all(|(key, inner)| t.get(key).is_some_and(|other| holds(inner, other))),
        (Value::Array(w), Value::Array(t)) => {
            w.len() == t.len() && w.iter().zip(t).all(|(a, b)| holds(a, b))
        }
        (a, b) => a == b,
    }
}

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
            let source = flat_document["rules"].as_array().expect("rules");
            assert_eq!(rules.len(), source.len(), "{path} {kind}");
            for (rule, written) in rules.iter().zip(source) {
                let value = flat_rule(&serde_json::to_value(rule).expect("a rule serializes"));
                assert!(holds(written, &value), "{path} {kind}: the typed rule lost or changed a written value\n{written}\n{value}");
            }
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

fn operation_of(child: &mut Value) -> &mut Value {
    &mut child["provides"][0]["operations"][0]
}

#[test]
fn a13_a_failure_is_raised_or_returned_never_both() {
    // The base child raises `errors` and returns `Outcome`: that is read (see the valid case).
    let error = refused_child(|v| {
        operation_of(v)["signature"]["returns"] = json!({"result": ["Outcome", "text"]})
    });
    assert!(error.message.contains("SM7"), "{}", error.message);
}

#[test]
fn a13_a_result_without_errors_is_read() {
    let mut node = child();
    operation_of(&mut node)["signature"]["returns"] = json!({"result": ["Outcome", "text"]});
    operation_of(&mut node)
        .as_object_mut()
        .map(|operation| operation.remove("errors"));
    assert!(parse_node6(node.to_string().as_bytes(), false).is_ok());
}

#[test]
fn a14_planned_is_the_only_lifecycle_and_it_is_read() {
    let mut node = child();
    node["lifecycle"] = json!("planned");
    operation_of(&mut node)["lifecycle"] = json!("planned");
    assert!(parse_node6(node.to_string().as_bytes(), false).is_ok());
    for value in [json!("built"), json!("removed"), json!(true), Value::Null] {
        refused_child(|v| v["lifecycle"] = value.clone());
    }
}

#[test]
fn a17_an_obligation_is_required_and_nothing_else() {
    let mut node = child();
    node["requires"][0]["obligation"] = json!("required");
    assert!(parse_node6(node.to_string().as_bytes(), false).is_ok());
    for value in [
        json!("optional"),
        json!("Required"),
        json!(true),
        Value::Null,
    ] {
        refused_child(|v| v["requires"][0]["obligation"] = value.clone());
    }
}

#[test]
fn a12_a_grant_holds_no_required_interfaces() {
    let error = refused_child(|v| v["requires"][0]["required_interfaces"] = json!(["verdicts"]));
    assert!(
        error.message.contains("required_interfaces"),
        "{}",
        error.message
    );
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
    let schema = node6_schema().expect("the schema is generated");
    assert_eq!(unmapped(&schema, FIELDS), Vec::<String>::new());
}

#[test]
fn mutation_a_field_without_an_entry_fails_the_control() {
    let schema = node6_schema().expect("the schema is generated");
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

/// Review of #2494 (P2): a marker-6 root that declares `uml` must serialize back, with its presence kept.
#[test]
fn a_root_with_uml_declarations_serializes_back_to_the_same_document() {
    let text = include_str!("../../../fixtures/target-uml/.archkeel.json");
    let node = parse_node6(text.as_bytes(), true).expect("the root reads");
    let written = serde_json::to_value(&node).expect("the root serializes");
    let read: Value = serde_json::from_str(text).expect("json");
    assert_eq!(written["declarations"]["uml"], read["declarations"]["uml"]);
    let again = parse_node6(written.to_string().as_bytes(), true).expect("the written root reads");
    assert_eq!(serde_json::to_value(&again).unwrap(), written);
}

/// Review of #2487 (P2): serde accepts a struct as an array. A record of the grammar is an object; an array in its
/// place is refused with a named error, at every depth.
#[test]
fn a_record_given_as_an_array_is_refused_at_every_depth() {
    let positional = [
        // a signature as [parameters, returns]
        |v: &mut Value| {
            v["provides"][0]["operations"][0]["signature"] = json!([[], "Outcome"]);
        },
        // a parameter as [name, type, omittable]
        |v: &mut Value| {
            v["provides"][0]["operations"][0]["signature"]["parameters"][0] =
                json!(["parts", "text", true]);
        },
        // an operation as [name]
        |v: &mut Value| {
            v["provides"][0]["operations"][0] = json!(["decide_system"]);
        },
        // a field of a record type as [name, type]
        |v: &mut Value| {
            v["types"][0]["fields"][0] = json!(["status", "text"]);
        },
    ];
    for (index, edit) in positional.into_iter().enumerate() {
        let error = refused_child(edit);
        assert!(
            error.message.contains("must be an object"),
            "case {index}: {error:?}"
        );
    }
    let mut root = root();
    root["scan"] = json!(["rust", ["native"], ""]);
    let error = parse_node6(root.to_string().as_bytes(), true).expect_err("a positional scan");
    assert!(error.message.contains("must be an object"), "{error:?}");
}

/// Replaces the `NodePresence` guarantee of marker-5 (missing, null, value) for marker-6. A field with a minimum of
/// one item refuses `[]` (absence is how it says "none"); a field that allows `[]` keeps it distinct from absence
/// through a read and a write; a null is refused for every optional field.
#[test]
fn absent_and_empty_stay_distinct_and_null_is_refused() {
    let (keeps_empty, refuses_empty) = (
        [
            "forbidden_responsibilities",
            "provides",
            "types",
            "requires",
        ]
        .as_slice(),
        ["modules"].as_slice(),
    );
    for field in keeps_empty.iter().chain(refuses_empty) {
        let mut absent = child();
        absent.as_object_mut().unwrap().remove(*field);
        let written = serde_json::to_value(read_child(&absent).unwrap()).unwrap();
        assert!(
            written.get(*field).is_none(),
            "{field}: absent stays absent"
        );
        let mut empty = absent.clone();
        empty[*field] = json!([]);
        if keeps_empty.contains(field) {
            let written = serde_json::to_value(read_child(&empty).unwrap()).unwrap();
            assert_eq!(written[*field], json!([]), "{field}: empty stays empty");
        } else {
            assert!(read_child(&empty).is_err(), "{field}: empty is refused");
        }
        let mut null = absent;
        null[*field] = Value::Null;
        assert!(read_child(&null).is_err(), "{field}: null is refused");
    }
    // A grant needs its `through`: absent is refused, empty is a type-only grant.
    let mut grant = child();
    grant["requires"][0]
        .as_object_mut()
        .unwrap()
        .remove("through");
    assert!(read_child(&grant).is_err());
    grant["requires"][0]["through"] = json!([]);
    assert!(read_child(&grant).is_ok());
}
