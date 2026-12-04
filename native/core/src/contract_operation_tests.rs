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
    assert_eq!(result["components"][1]["planned"], true);
    assert_eq!(result["requires"][0]["target"], "payments");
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
