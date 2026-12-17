// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The real marker-6 example (`map-page`, review branch `docs/review/contract-minimal`) through the Core contract operation.

use super::{tests::request, COLLECTION_STARTS};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const MAP_PAGE: &str = include_str!("../fixtures/v6_fixtures/map_page.json");

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repository(name: &str, documents: &Value) -> Folder {
    let root = std::env::temp_dir().join(format!("archkeel-v6-{name}-{}", std::process::id()));
    for (dir, document) in documents.as_object().unwrap() {
        let at = root.join(dir);
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join(".archkeel.json"), document.to_string()).unwrap();
    }
    Folder(fs::canonicalize(root).unwrap())
}

fn read(root: &Folder) -> Value {
    let mut request = request(&root.0);
    request["mode"] = json!("contract_v2");
    let before = COLLECTION_STARTS.get();
    let mut out = Vec::new();
    let (code, message) = crate::write_scan(request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 0, "{message:?}");
    assert_eq!(COLLECTION_STARTS.get(), before);
    let response: Value = serde_json::from_slice(&out).unwrap();
    assert!(response.get("verdict").is_none());
    response
}

fn contract(response: &Value) -> &Value {
    response.get("contract_result").unwrap_or(response)
}

#[test]
fn the_real_example_reaches_the_result_as_the_documents_it_was_read_from() {
    let fixture: Value = serde_json::from_str(MAP_PAGE).unwrap();
    let root = repository("map-page", &fixture);
    let response = read(&root);
    let result = contract(&response);
    assert_eq!(result["outcome"], "completed", "{result}");
    assert_eq!(result["contract_schema"], "archkeel-contract-6");
    assert_eq!(
        result["nodes"],
        Value::Null,
        "the lossy projection is not exported"
    );
    for (dir, document) in fixture.as_object().unwrap() {
        let file = if dir.is_empty() {
            ".archkeel.json".to_owned()
        } else {
            format!("{dir}/.archkeel.json")
        };
        assert_eq!(&result["documents"][&file], document, "{file}");
    }
}

fn example(name: &str) -> (Folder, Value) {
    let root = repository(name, &serde_json::from_str::<Value>(MAP_PAGE).unwrap());
    let response = read(&root);
    (root, contract(&response).clone())
}

fn type_of<'a>(model: &'a Value, name: &str) -> &'a Value {
    model["types"]
        .as_array()
        .and_then(|types| types.iter().find(|t| t["name"] == name))
        .expect("the type is declared")
}

#[test]
fn the_operation_family_survives_binding_async_parameters_return_and_errors() {
    let (_root, result) = example("operation");
    let api = &result["documents"]["studio/src/studio-api/.archkeel.json"];
    let operation = &api["provides"][0]["operations"][0];
    assert_eq!(operation["async"], true);
    assert_eq!(
        operation["binding"],
        "studio.studio.src.studio_x2d_api_x2e_ts:fetchMapPage"
    );
    assert_eq!(
        operation["signature"]["returns"],
        "studio-model.MapResponse"
    );
    assert_eq!(
        operation["signature"]["parameters"][2]["type"]["optional"],
        "text"
    );
    assert_eq!(
        operation["signature"]["parameters"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(operation["errors"][0], "Error");
    assert_eq!(
        api["types"][0]["fields"][0],
        json!({"name": "message", "type": "text"})
    );
}

#[test]
fn the_type_family_survives_members_omittable_lifecycle_and_values() {
    let (_root, result) = example("types");
    let model = &result["documents"]["studio/src/studio-model/.archkeel.json"];
    let response = type_of(model, "MapResponse");
    assert_eq!(response["fields"].as_array().unwrap().len(), 20);
    assert_eq!(response["fields"][0]["name"], "snapshot");
    assert_eq!(
        response["fields"][19],
        json!({"name": "declared_uml", "type": {"optional": "DeclaredUml"}, "omittable": true})
    );
    let view = type_of(model, "MapView");
    assert_eq!(view["kind"], "enumeration");
    assert_eq!(view["lifecycle"], "planned");
    assert!(view.get("binding").is_none());
    assert_eq!(view["values"].as_array().unwrap().len(), 4);
    assert_eq!(
        type_of(model, "StudioItem")["fields"]
            .as_array()
            .unwrap()
            .len(),
        42
    );
}

#[test]
fn the_grant_family_survives_obligation_through_and_uses() {
    let (_root, result) = example("grants");
    let workspace = &result["documents"]["studio/src/app/.archkeel.json"];
    assert_eq!(workspace["requires"][0]["obligation"], "required");
    assert_eq!(workspace["requires"][0]["through"][0], "map.fetchMapPage");
    assert_eq!(workspace["requires"][1]["through"], json!([]));
    assert_eq!(workspace["requires"][1]["uses"][0]["type"], "MapResponse");
    assert_eq!(
        workspace["requires"][1]["uses"][0]["members"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
}

#[test]
fn what_no_check_reads_is_named_as_a_hold_so_no_pass_can_rest_on_it() {
    let root = repository("holds", &serde_json::from_str::<Value>(MAP_PAGE).unwrap());
    let response = read(&root);
    let holds = contract(&response)["holds"].as_array().unwrap().clone();
    let has = |capability: &str, component: &str, item: &str| {
        holds.iter().any(|hold| {
            hold["capability"] == capability
                && hold["component"] == component
                && hold["item"] == item
        })
    };
    assert!(
        has("X9 obligation", "workspace", "requires studio-api"),
        "{holds:?}"
    );
    assert!(
        has(
            "S8 signature conformity",
            "studio-api",
            "provides.map.fetchMapPage"
        ),
        "{holds:?}"
    );
    assert!(
        has("S8 member conformity", "studio-model", "MapResponse"),
        "{holds:?}"
    );
    assert!(
        has("S8 member conformity", "workspace", "uses of studio-model"),
        "{holds:?}"
    );
}

#[test]
fn grant_separates_explicit_operations_from_auto_granted_type_bindings() {
    let types: Vec<Value> = (1..=20)
        .map(|i| {
            json!({
                "kind": "opaque",
                "name": format!("Type{i}"),
                "binding": format!("app.provider:Type{i}")
            })
        })
        .collect();
    let docs = json!({
        "": {
            "schema": "archkeel-contract-6",
            "id": "root",
            "responsibilities": ["Own the system."]
        },
        "provider": {
            "schema": "archkeel-contract-6",
            "id": "provider",
            "responsibilities": ["Provide operations and types."],
            "provides": [{
                "id": "other",
                "operations": [
                    {
                        "name": "op1",
                        "binding": "app.provider:op1",
                        "signature": {"parameters": [{"name": "x", "type": "Type1"}], "returns": "unit"}
                    }
                ]
            }, {
                "id": "api",
                "operations": [
                    {
                        "name": "second",
                        "binding": "app.provider:second",
                        "signature": {"parameters": [], "returns": "Type2"}
                    },
                    {
                        "name": "first",
                        "binding": "app.provider:first"
                    },
                    {
                        "name": "future",
                        "binding": "app.provider:future",
                        "signature": {"parameters": [], "returns": "Type3"},
                        "lifecycle": "planned"
                    },
                    {
                        "name": "unbound",
                        "signature": {"parameters": [], "returns": "Type4"}
                    }
                ]
            }],
            "types": types,
            "constants": [{"name": "CONST1", "type": "integer", "binding": "app.provider:CONST1"}]
        },
        "consumer": {
            "schema": "archkeel-contract-6",
            "id": "consumer",
            "responsibilities": ["Consume one operation and the full API."],
            "requires": [{
                "component": "provider",
                "rationale": "Call op1 and use the API.",
                "through": ["other.op1", "api"]
            }]
        }
    });
    let root = repository("grant-projection-split", &docs);
    let response = read(&root);
    let result = contract(&response);
    assert_eq!(result["outcome"], "completed", "{result}");
    let requires = result["requires"].as_array().unwrap();
    assert_eq!(requires.len(), 1);
    let grant = &requires[0];
    assert_eq!(
        grant["through"],
        json!([
            "app.provider:op1",
            "app.provider:second",
            "app.provider:first"
        ])
    );
    assert_eq!(
        grant["granted_operations"],
        json!(["other.op1", "api.second", "api.first"])
    );
    assert_eq!(
        result["documents"]["consumer/.archkeel.json"]["requires"][0]["through"],
        json!(["other.op1", "api"])
    );
    // F4: op grants include ONLY types referenced by granted operation signatures, never all
    // unrelated provider types or constants.
    assert_eq!(
        grant["type_bindings"],
        json!(["app.provider:Type1", "app.provider:Type2"])
    );
}

#[test]
fn whole_interface_selectors_refuse_unknown_duplicate_and_overlapping_entries() {
    let docs = json!({
        "": {"schema":"archkeel-contract-6","id":"app","responsibilities":["Own the app."]},
        "provider": {
            "schema":"archkeel-contract-6","id":"provider","responsibilities":["Provide operations."],
            "provides":[
                {"id":"api","operations":[
                    {"name":"read","binding":"app.provider:read"},
                    {"name":"future","binding":"app.provider:future","lifecycle":"planned"},
                    {"name":"unbound"}
                ]},
                {"id":"other","operations":[{"name":"synonym","binding":"app.provider:read"}]},
                {"id":"later","operations":[{"name":"future","binding":"app.provider:future","lifecycle":"planned"}]},
                {"id":"unbound","operations":[{"name":"unknown"}]}
            ]
        },
        "consumer": {
            "schema":"archkeel-contract-6","id":"consumer","responsibilities":["Use one interface."],
            "requires":[{"component":"provider","rationale":"Read from the provider.","through":[]}]
        }
    });
    for (index, (through, expected)) in [
        (json!(["missing"]), "SM3"),
        (json!(["api.missing"]), "SM3"),
        (json!(["api", "api"]), "items are not unique"),
        (json!(["api", "api.read"]), "overlaps"),
        (json!(["api.read", "api"]), "overlaps"),
        (json!(["api", "api.future"]), "overlaps"),
        (json!(["api.unbound"]), "SM14"),
        (json!(["later"]), "no active bound operation"),
        (json!(["unbound"]), "no active bound operation"),
        (json!(["api", "other.synonym"]), "repeats the binding"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut probe = docs.clone();
        probe["consumer"]["requires"][0]["through"] = through;
        let response = read(&repository(&format!("invalid-interface-{index}"), &probe));
        let result = contract(&response);
        assert_eq!(result["outcome"], "refused", "{result}");
        assert_eq!(result["issues"][0]["path"], "consumer/.archkeel.json");
        let message = result["issues"][0]["message"].as_str().unwrap();
        assert!(message.contains(expected), "{message}");
        assert_eq!(result["requires"], json!([]));
    }
}

#[test]
fn whole_interfaces_project_member_uses_but_single_operations_do_not() {
    let docs = json!({
        "": {"schema":"archkeel-contract-6","id":"app","responsibilities":["Own the app."]},
        "provider": {
            "schema":"archkeel-contract-6","id":"provider","responsibilities":["Provide operations."],
            "types":[{"kind":"opaque","name":"Id","binding":"app.provider:Id",
                "methods":[{"name":"read"}]}],
            "provides":[
                {"id":"api","operations":[{"name":"get","binding":"app.provider:get",
                    "signature":{"parameters":[],"returns":"Id"}}],
                    "uses":[{"type":"Id","members":["read"]}]},
                {"id":"identifier","operations":[],"uses":[{"type":"Id","members":["read"]}]}
            ]
        },
        "consumer": {
            "schema":"archkeel-contract-6","id":"consumer","responsibilities":["Use one interface."],
            "requires":[{"component":"provider","rationale":"Read from the provider.","through":[]}]
        }
    });
    for (selector, operations, permits_read) in [
        ("api", Some(json!(["api.get"])), true),
        ("api.get", Some(json!(["api.get"])), false),
        ("identifier", None, true),
    ] {
        let mut probe = docs.clone();
        probe["consumer"]["requires"][0]["through"] = json!([selector]);
        let response = read(&repository(&format!("interface-use-{selector}"), &probe));
        let result = contract(&response);
        assert_eq!(result["outcome"], "completed", "{result}");
        assert_eq!(
            result["requires"][0].get("granted_operations"),
            operations.as_ref()
        );
        assert_eq!(
            result["requires"][0]["type_bindings"],
            json!(["app.provider:Id"])
        );
        assert_eq!(
            result["documents"]["provider/.archkeel.json"]["provides"],
            docs["provider"]["provides"],
        );
        let consumer = result["contract"]["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == "consumer")
            .unwrap();
        let uses = consumer["requires"][0].get("uses");
        let expected = json!([{
            "type_name":"Id","type_binding":"app.provider:Id","members":["read"]
        }]);
        assert_eq!(uses, permits_read.then_some(&expected), "{selector}");
        assert!(result["holds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|hold| hold["field"] == "Interface.uses" && hold["item"] == "identifier"));
    }
}

#[test]
fn malformed_external_type_names_the_provider_file_and_type_index() {
    let docs = json!({
        "": {"schema":"archkeel-contract-6","id":"app","responsibilities":["Own the app."]},
        "src/api": {"schema":"archkeel-contract-6","id":"provider","responsibilities":["Describe shared types."],
            "types":[{"kind":"opaque","name":"Local"},
                     {"kind":"external","name":"PythonRandom","reference":"random"}]}
    });
    let response = read(&repository("invalid-external-reference", &docs));
    let result = contract(&response);
    assert_eq!(result["outcome"], "refused");
    let issue = &result["issues"][0];
    assert_eq!(issue["path"], "src/api/.archkeel.json");
    let message = issue["message"].as_str().unwrap();
    assert!(
        message.contains("/types/1: reference must name module:Name"),
        "{message}"
    );
}

#[test]
fn external_reference_round_trips_once_for_two_consumers() {
    let mut docs = json!({"": {
        "schema":"archkeel-contract-6", "id":"provider","responsibilities":["Describe a shared type."],
        "types":[{"kind":"external","name":"PythonRandom","reference":"random:Random"}],
        "provides":[{"id":"api","operations":[{"name":"draw","binding":"app:draw",
            "signature":{"parameters":[{"name":"rng","type":"PythonRandom"}],"returns":"integer"}}]}]
    }});
    for id in ["first", "second"] {
        docs[id] = json!({"schema":"archkeel-contract-6", "id":id, "responsibilities":["Draw a value."],
            "requires":[{"component":"provider","through":["api.draw"],"rationale":"Draw a value."}]});
    }
    let response = read(&repository("external-reference", &docs));
    let result = contract(&response);
    assert_eq!(result["documents"][".archkeel.json"], docs[""], "{result}");
    assert_eq!(result["issues"], json!([]));
    let grants = result["requires"].as_array().unwrap();
    assert_eq!(grants.len(), 2);
    for grant in grants {
        assert_eq!(grant["through"], json!(["app:draw"]));
        assert!(grant.get("type_bindings").is_none());
    }
    assert!(!result["components"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["public"].to_string().contains("random:Random")));
}
