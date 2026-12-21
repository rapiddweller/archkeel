// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{tests::request, COLLECTION_STARTS};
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
    request["mode"] = json!("contract_v2");
    let before = COLLECTION_STARTS.get();
    let eval_before = archkeel_eval::testing::rule_execution_count();
    let mut out = Vec::new();
    let (code, message) = crate::write_scan(request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 0, "{message:?}");
    assert_eq!(COLLECTION_STARTS.get(), before);
    assert_eq!(archkeel_eval::testing::rule_execution_count(), eval_before);
    let response: Value = serde_json::from_slice(&out).unwrap();
    assert!(response.get("frame").is_none());
    assert!(response.get("verdict").is_none());
    response
}

#[test]
fn legacy_contract_operation_is_refused() {
    let root = folder("legacy-operation");
    let mut request = request(&root.0);
    request["mode"] = json!("contract");
    let mut out = Vec::new();
    let (code, error) = crate::write_scan(request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    let refusal: Value = serde_json::from_str(&error.unwrap().to_string()).unwrap();
    assert_eq!(refusal["protocol"], "archkeel-core-refusal-1");
    assert!(refusal["reason"].as_str().unwrap().contains("contract_v2"));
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
    let response = read(&root.0);
    assert_eq!(response["revision"]["files"].as_object().unwrap().len(), 2);
    assert_eq!(response["documents"][".archkeel.json"], shop);
    assert_eq!(
        response["documents"]["payments/.archkeel.json"],
        node("payments")
    );
    assert_eq!(
        response["contract"]["rules"][0]["kind"],
        "interface_boundary"
    );
    assert_eq!(
        response["contract"]["rules"][0]["value"]["include_type_checking"],
        true
    );
    assert_eq!(
        response["contract"]["declarations"]["public_api"][0],
        "shop.api:Order"
    );
    shop["rules"][0]["include_type_checking"] = json!(false);
    put(&root.0, &shop);
    let changed = read(&root.0);
    assert_eq!(
        changed["contract"]["rules"][0]["value"]["include_type_checking"],
        false
    );
    assert_ne!(
        response["revision"]["digest"],
        changed["revision"]["digest"]
    );
}

#[test]
fn typed_read_refuses_duplicate_ids_without_a_partial_tree() {
    let root = folder("typed-duplicate");
    put(&root.0, &node("shop"));
    put(&root.0.join("child"), &node("shop"));
    let response = read(&root.0);
    assert_eq!(response["outcome"], "refused");
    assert!(response["contract"].is_null());
    assert!(response["documents"].is_null());
    assert_eq!(response["issues"][0]["kind"], "duplicate_id");
}

#[test]
fn contract_returns_declared_architecture_for_a_folder_without_code_or_configuration() {
    let root = folder("target");
    let mut shop = node("shop");
    shop["requires"] = json!([{"component": "payments", "rationale": "Charge the order.",
        "through": ["api.charge"],"lifecycle":"planned"}]);
    shop["rules"] = json!([{"kind": "layer_order", "id": "layers", "rationale": "Keep direction.",
        "decided_by": "architect", "provenance": ["design.md"], "layers": ["outer", "inner"]}]);
    put(&root.0, &shop);
    let mut payments = node("payments");
    payments["provides"] = json!([{"id":"api","operations":[{"name":"charge","binding":"shop.payments:charge","lifecycle":"planned"}]}]);
    payments["lifecycle"] = json!("planned");
    put(&root.0.join("gap").join("payment-folder"), &payments);
    let result = read(&root.0);
    assert_eq!(result["outcome"], "completed", "{result}");
    assert_eq!(result["components"][0]["id"], "shop");
    assert_eq!(
        result["components"][0]["name"],
        root.0.file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(result["components"][1]["parent"], "shop");
    assert_eq!(result["components"][1]["name"], "payments");
    assert_eq!(result["components"][1]["is_planned"], true);
    assert_eq!(
        result["components"][1]["planned"],
        json!(["shop.payments:charge"])
    );
    assert_eq!(
        result["documents"][".archkeel.json"]["requires"],
        shop["requires"]
    );
    assert_eq!(result["requires"], json!([]));
    assert_eq!(result["layers"][0]["layers"], json!(["outer", "inner"]));
    assert_eq!(result["revision"]["files"].as_object().unwrap().len(), 2);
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

/// A retired contract is refused by the real Core, and the refusal names the retired generation.
#[test]
fn a_retired_contract_is_refused_by_its_name() {
    let marker_5 = folder("retired-marker-5");
    let mut retired = node("shop");
    retired["schema"] = json!("archkeel-contract-5");
    put(&marker_5.0, &retired);
    let flat = folder("retired-flat");
    let flat_file = json!({"schema_version": "3.26.0", "components": [], "rules": []});
    put(&flat.0, &flat_file);
    for (root, retired_name) in [
        (&marker_5.0, "\"archkeel-contract-5\" was removed in 5.0"),
        (
            &flat.0,
            "flat contract format (`schema_version`) was removed in 5.0",
        ),
    ] {
        let response = read(root);
        assert_eq!(response["outcome"], "refused", "{response}");
        assert!(response["contract"].is_null());
        assert!(response["documents"].is_null());
        let message = response["issues"][0]["message"].as_str().unwrap();
        assert!(message.contains(retired_name), "{message}");
        assert!(message.contains("RETIRED FORMAT"), "{message}");
        assert!(!message.contains("archkeel init"), "{message}");
        assert!(message.contains("migration-4-to-5.md#7-"), "{message}");
    }
}
