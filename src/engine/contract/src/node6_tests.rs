// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The marker-6 reader: one valid case, and one targeted negative control for each guarantee of the
//! frozen grammar (`GRAMMAR-FREEZE.md`, review branch `review/contract-minimal`).

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::ErrorKind;
use crate::node6_parse::{parse_layout6, parse_node6, Node6};
use crate::node6_projection::{Fate, FIELDS};
use crate::node6_schema::node6_schema;

/// The sha256 of the canonical JSON of `$defs` and `x-semantic` of the frozen schema.
const FROZEN_GRAMMAR_DIGEST: &str =
    "9dc227aca67da5ef13fd98a0af5c0e1117ba53847926ebf1279da2bb00e091c5";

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
    assert!(
        error
            .message
            .contains("\"archkeel-contract-5\" was removed in 5.0"),
        "{}",
        error.message
    );
}

#[test]
fn a_flat_contract_is_refused_by_its_name() {
    let flat = json!({"schema_version": "3.26.0", "components": [], "rules": []});
    let error = parse_node6(flat.to_string().as_bytes(), true).expect_err("a flat contract");
    assert_eq!(error.kind, ErrorKind::Version);
    assert!(
        error
            .message
            .contains("flat contract format (`schema_version`)"),
        "{}",
        error.message
    );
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
    for selector in [
        "Decide-system",
        ".operation",
        "api.",
        "api.op.more",
        "app.api:op",
    ] {
        refused_child(|v| v["requires"][0]["through"] = json!([selector]));
    }
}

#[test]
fn a_type_is_a_closed_form_and_a_signature_has_both_keys() {
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]["parameters"][0]["type"] =
            json!("Option<&Model>")
    });
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]["parameters"][0]["type"] =
            json!({"bag": "text"})
    });
    refused_child(|v| {
        v["provides"][0]["operations"][0]["signature"]["parameters"][0]["type"] =
            json!({"set": "text", "list": "text"})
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
fn projected_components_keep_the_node_text_in_order() {
    for (mut document, is_root) in [(root(), true), (child(), false)] {
        let project = |node: &Value| {
            let parsed = parse_node6(node.to_string().as_bytes(), is_root).unwrap();
            crate::node6_projection::project(&parsed).unwrap().component
        };
        let absent = project(&document);
        assert!(absent.forbidden_responsibilities().is_empty());
        assert!(absent.layer().is_none());

        document["responsibilities"] = json!(["Second.", "First."]);
        document["forbidden_responsibilities"] = json!(["Two.", "One."]);
        document["layer"] = json!("transport");
        let component = project(&document);
        assert_eq!(
            component.responsibilities().as_slice(),
            ["Second.", "First."]
        );
        assert_eq!(
            component.forbidden_responsibilities().as_slice(),
            ["Two.", "One."]
        );
        assert_eq!(component.layer().as_deref(), Some("transport"));
    }
}

#[test]
fn only_the_root_holds_rules_declarations_and_scan_exclude() {
    refused_child(|v| v["rules"] = json!([]));
    refused_child(|v| v["declarations"] = json!({}));
    refused_child(|v| {
        v["scan"] = json!({"language": "rust", "roots": ["x"], "namespace": "x", "exclude": ["y"]})
    });
}

#[test]
fn a_child_node_accepts_and_projects_valid_scan_and_refuses_invalid_scan() {
    let mut valid = child();
    valid["scan"] = json!({
        "language": "typescript",
        "roots": ["child/src"],
        "namespace": "child",
        "tsconfig": "child/tsconfig.json"
    });
    let parsed = read_child(&valid).expect("valid child scan is accepted");
    let projected = crate::node6_projection::project(&parsed).expect("child scan projects");
    let scope = projected
        .component
        .scan()
        .as_ref()
        .expect("Component::scan returns Some");
    assert_eq!(scope.language(), "typescript");
    assert_eq!(scope.roots(), &["child/src"]);
    assert_eq!(scope.namespace(), "child");
    assert_eq!(scope.tsconfig().as_deref(), Some("child/tsconfig.json"));

    // Invalid child scan forms are refused: partial, empty, unsafe path, null, or root-only exclude.
    refused_child(|v| v["scan"] = json!({}));
    refused_child(|v| v["scan"] = json!({"language": "rust"}));
    refused_child(|v| {
        v["scan"] = json!({"language": "rust", "roots": ["child/"], "namespace": "x"})
    });
    refused_child(|v| v["scan"] = Value::Null);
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

/// The frozen schema file of the review freeze `068c980f8` with the recorded updates in AD-3405
/// (AD-3423/AD-3426 removals, AD-3431 budget removals, `signature_conformity`, `scan.exclude`, and
/// OD-4 `ChildScan` on `ChildNode`) and explicit ownership (AD-3927) and class reviews (AD-2695).
const FROZEN_FILE: &str = include_str!("../../../../schema/archkeel-contract-6.schema.json");
const FROZEN_FILE_SHA256: &str = "ab2ca33c0c090d901b31a28084d6352cf7df40e39a016ff8841d9abf0eba8dcf";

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

#[path = "node6_shape_tests.rs"]
mod shape_tests;
