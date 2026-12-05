// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{tests::request, COLLECTION_STARTS};
use archkeel_contract::{NodeObject, ProjectionStatus, NODE_FIELDS};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> Folder {
    let path =
        std::env::temp_dir().join(format!("archkeel-contract-{name}-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    Folder(fs::canonicalize(path).unwrap())
}

fn node(id: &str) -> Value {
    json!({
        "schema": archkeel_contract::NODE_SCHEMA,
        "id": id,
        "responsibilities": ["Own its directory."],
        "forbidden_responsibilities": []
    })
}

fn put(dir: &Path, node: &Value) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(".archkeel.json"), node.to_string()).unwrap();
}

fn read(root: &Path) -> Value {
    let mut request = request(root);
    request["mode"] = json!("contract");
    let before = COLLECTION_STARTS.get();
    let eval_before = archkeel_eval::rule_execution_count();
    let mut out = Vec::new();
    let (code, message) = crate::write_scan(request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 0, "{message:?}");
    assert_eq!(COLLECTION_STARTS.get(), before);
    assert_eq!(archkeel_eval::rule_execution_count(), eval_before);
    let response: Value = serde_json::from_slice(&out).unwrap();
    assert!(response.get("frame").is_none());
    assert!(response.get("verdict").is_none());
    response
}

#[test]
fn typed_read_keeps_rules_and_declarations_without_collection() {
    let root = folder("typed-contract");
    let mut shop = node("shop");
    shop["rules"] = json!([{
        "id": "boundary", "kind": "interface_boundary", "rationale": "Keep the public API.",
        "decided_by": "architect", "include_type_checking": true, "provenance": ["design.md"]
    }]);
    shop["declarations"] = json!({
        "public_api": ["shop.api:Order"], "public_api_provenance": ["design.md"]
    });
    put(&root.0, &shop);
    put(&root.0.join("payments"), &node("payments"));
    let identity = archkeel_collect::Identity {
        root: root.0.to_str().unwrap(),
        config: "",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let before = COLLECTION_STARTS.get();
    let (tree, _) = crate::contract_operation::read_tree(&identity, 1024 * 1024).unwrap();
    assert_eq!(COLLECTION_STARTS.get(), before);
    assert_eq!(tree.revision().as_ref().unwrap().files().len(), 2);
    assert!(matches!(
        &tree.root().rules()[0],
        archkeel_contract::Rule::InterfaceBoundary(rule) if *rule.include_type_checking()
    ));
    assert_eq!(
        tree.root().declarations().as_ref().unwrap().public_api()[0].as_text(),
        "shop.api:Order"
    );
}

#[test]
fn typed_read_refuses_duplicate_ids_without_a_partial_tree() {
    let root = folder("typed-duplicate");
    put(&root.0, &node("shop"));
    put(&root.0.join("child"), &node("shop"));
    let identity = archkeel_collect::Identity {
        root: root.0.to_str().unwrap(),
        config: "",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let before = COLLECTION_STARTS.get();
    let error = match crate::contract_operation::read_tree(&identity, 1024 * 1024) {
        Ok(_) => panic!("a duplicate ID must be refused"),
        Err(error) => error,
    };
    assert!(matches!(
        error.kind,
        crate::contract_result::IssueKind::DuplicateId
    ));
    assert_eq!(COLLECTION_STARTS.get(), before);
}

#[test]
fn contract_returns_declared_architecture_for_a_folder_without_code_or_configuration() {
    let root = folder("target");
    let mut shop = node("shop");
    shop["requires"] = json!([{"component": "payments", "rationale": "Charge the order."}]);
    shop["rules"] = json!([{"kind": "layer_order", "id": "layers", "rationale": "Keep direction.",
        "decided_by": "architect", "provenance": ["design.md"], "layers": ["outer", "inner"]}]);
    put(&root.0, &shop);
    let mut payments = node("payments");
    payments["planned"] = json!([]);
    put(&root.0.join("gap").join("payment-folder"), &payments);
    let result = read(&root.0);
    assert_eq!(result["outcome"], "completed", "{result}");
    assert_eq!(result["components"][0]["id"], "shop");
    assert_eq!(
        result["components"][0]["name"],
        root.0.file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(result["components"][1]["parent"], "shop");
    assert_eq!(result["components"][1]["name"], "payment-folder");
    assert_eq!(result["components"][1]["is_planned"], true);
    assert_eq!(result["components"][1]["planned"], json!([]));
    assert_eq!(result["requires"][0]["target"], "payments");
    assert_eq!(result["layers"][0]["layers"], json!(["outer", "inner"]));
    assert_eq!(result["revision"]["files"].as_object().unwrap().len(), 2);
}

#[test]
fn contract_preserves_all_projected_node_fields() {
    let root = folder("target-fields");
    // The projection limits are listed in contract_result.rs.
    let shop = json!({
        "schema": archkeel_contract::NODE_SCHEMA,
        "id": "shop",
        "responsibilities": ["Take orders."],
        "forbidden_responsibilities": ["Do not process payments."],
        "layer": "entry",
        "decided_by": "architect",
        "public": ["shop.api:Order"],
        "planned": ["shop.api:Future"],
        "scan": {
            "language": "typescript", "roots": ["src"], "namespace": "shop",
            "tsconfig": "tsconfig.json"
        },
        "requires": [{
            "component": "payments", "rationale": "Charge the order.",
            "through": ["shop.pay:charge"], "decided_by": "agent"
        }],
        "rules": [{
            "id": "cycles", "kind": "no_component_cycles", "rationale": "Keep direction.",
            "decided_by": "architect", "components": ["payments"], "provenance": ["design.md"]
        }, {
            "id": "boundary", "kind": "interface_boundary", "rationale": "Keep the public API.",
            "decided_by": "architect", "include_type_checking": true, "provenance": ["design.md"]
        }],
        "declarations": {
            "premises": [{
                "id": "stdlib", "name": "standard_library_unchanged",
                "rationale": "The project leaves the standard library unchanged.",
                "provenance": ["design.md"]
            }],
            "window_patterns": [{
                "id": "window", "premise_id": "approval", "window_kind": "python_import_system",
                "site": {
                    "path": "tools/run.py", "caller": "run",
                    "witness": {"exact_operation": {
                        "anchor": "1".repeat(64), "digest": "2".repeat(64)
                    }}
                },
                "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
                "rationale": "Review this operation.", "entry_digest": "0".repeat(64)
            }],
            "measurement_budgets": [{"name": "cycle_edges", "provenance": ["design.md"]}],
            "facade_budgets": [{"component": "shop", "max_names": 2, "provenance": ["design.md"]}],
            "coupling_budgets": [{
                "source": "payments", "target": "shop", "max_names": 1, "provenance": ["design.md"]
            }],
            "public_api": ["shop.api:Order"], "public_api_provenance": ["design.md"]
        }
    });
    put(&root.0, &shop);
    put(&root.0.join("payments"), &node("payments"));
    let result = read(&root.0);
    assert_eq!(result["outcome"], "completed", "{result}");
    check_grammar_projection(&shop, &result).unwrap();
    assert_eq!(
        result["components"][0],
        json!({
            "id": "shop", "path": "", "parent": null, "name": root.0.file_name().unwrap().to_str(),
            "responsibilities": shop["responsibilities"],
            "forbidden_responsibilities": shop["forbidden_responsibilities"],
            "layer": "entry", "is_planned": false, "planned": ["shop.api:Future"],
            "decided_by": "architect", "public": ["shop.api:Order"], "scan": shop["scan"]
        })
    );
    assert_eq!(
        result["requires"],
        json!([{
            "source": "shop", "target": "payments", "rationale": "Charge the order.",
            "through": ["shop.pay:charge"], "decided_by": "agent"
        }])
    );
    assert_eq!(
        result["rules"],
        json!([{
            "id": "cycles", "kind": "no_component_cycles", "rationale": "Keep direction.",
            "decided_by": "architect", "components": ["payments"]
        }, {
            "id": "boundary", "kind": "interface_boundary", "rationale": "Keep the public API.",
            "decided_by": "architect"
        }])
    );
    assert_eq!(
        result["declarations"],
        json!({
            "premises": [{"id": "stdlib", "name": "standard_library_unchanged"}],
            "window_patterns": 1, "measurement_budgets": 1, "facade_budgets": 1, "coupling_budgets": 1
        })
    );
}

fn check_grammar_projection(node: &Value, result: &Value) -> Result<(), String> {
    let component = &result["components"][0];
    for field in NODE_FIELDS {
        let name = field.name;
        let label = format!("{:?}.{name}", field.object);
        let policy = field
            .projection
            .ok_or_else(|| format!("{label} has no projection status"))?;
        let (source, display, key) = match (field.object, name) {
            (NodeObject::Node, "requires" | "rules" | "declarations") => (node, result, name),
            (NodeObject::Node, _) => (node, component, name),
            (NodeObject::Requirement, "component") => {
                (&node["requires"][0], &result["requires"][0], "target")
            }
            (NodeObject::Requirement, _) => (&node["requires"][0], &result["requires"][0], name),
            (NodeObject::Scan, _) => (&node["scan"], &component["scan"], name),
        };
        assert!(
            source.get(name).is_some_and(|value| !value.is_null()),
            "fixture must set {label}"
        );
        match policy {
            ProjectionStatus::Projected => assert!(
                display.get(key).is_some_and(|value| !value.is_null()),
                "result must show {label}"
            ),
            ProjectionStatus::NotProjected(reason) => {
                assert!(!reason.is_empty(), "{label} needs a reason");
                assert!(display.get(key).is_none(), "{label} must not be projected");
            }
        }
    }
    Ok(())
}

#[test]
fn contract_refusal_does_not_return_partial_components() {
    let root = folder("target-refused");
    let missing = read(&root.0);
    assert_eq!(missing["issues"][0]["kind"], "missing_root");
    put(&root.0, &node("shop"));
    put(&root.0.join("other"), &node("shop"));
    let duplicate = read(&root.0);
    assert_eq!(duplicate["outcome"], "refused");
    assert_eq!(duplicate["revision"], Value::Null);
    assert_eq!(duplicate["components"], json!([]));
    assert_eq!(duplicate["issues"][0]["kind"], "duplicate_id");
    assert_eq!(duplicate["issues"][0]["path"], "other/.archkeel.json");
}
