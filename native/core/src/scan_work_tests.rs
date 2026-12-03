// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A parse-work refusal writes no frame, even after another file gave facts.

use std::path::Path;

use serde_json::{json, Value};

use super::tests::{repository, request};
use super::COLLECTION_STARTS;

fn assert_contract_refusal(request: &Value, expected: &str) {
    let before = COLLECTION_STARTS.get();
    let mut out = Vec::new();
    let (code, reason) =
        crate::write_response(crate::scan_answer, request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 2, "{expected}: {reason:?}");
    let reason: Value = serde_json::from_str(&reason.unwrap().to_string()).unwrap();
    assert_eq!(reason["kind"], "unsupported", "{reason}");
    assert_eq!(reason["subject"], "contract", "{reason}");
    assert!(
        reason["reason"].as_str().unwrap().contains(expected),
        "{reason}"
    );
    assert!(out.is_empty());
    assert_eq!(COLLECTION_STARTS.get(), before, "{reason}");
}

fn write_contract(root: &Path, path: &str, body: &Value) {
    std::fs::write(root.join(path), body.to_string()).unwrap();
}

fn empty_contract() -> Value {
    json!({"schema_version": "3.26.0", "components": [], "rules": []})
}

fn mount(path: &str) -> Value {
    json!({
        "id": "C-A", "label": "a", "packages": ["shop.a"],
        "responsibilities": ["Own a."], "forbidden_responsibilities": [],
        "provenance": ["README.md"], "inside": path
    })
}

#[test]
fn a_system_refuses_an_invalid_later_contract_before_any_collection() {
    let root = repository("system-preflight");
    let part = |name| {
        json!({
            "id": name, "title": name, "config": format!("{name}.toml"),
            "responsibilities": ["Check this part."],
            "forbidden_responsibilities": ["Check another part."],
            "provides": ["The result of this part."]
        })
    };
    write_contract(
        &root,
        "system.json",
        &json!({
            "schema_version": "archkeel-system-contract-1", "kind": "system", "title": "Fixture",
            "parts": [part("one"), part("two")], "interfaces": [], "rules": []
        }),
    );
    let config = std::fs::read_to_string(root.join("archkeel.toml")).unwrap();
    for name in ["one", "two"] {
        std::fs::write(
            root.join(format!("{name}.toml")),
            config.replace("architecture-contract.json", &format!("{name}.json")),
        )
        .unwrap();
    }
    write_contract(&root, "one.json", &empty_contract());
    let mut request = request(&root);
    request["config"] = json!("system.json");

    let mut invalid = empty_contract();
    invalid["rules"] = json!([{"kind": "unknown_rule"}]);
    write_contract(&root, "two.json", &invalid);
    assert_contract_refusal(&request, "rules[0].kind");

    let mut mounted = empty_contract();
    mounted["components"] = json!([mount("inside.json")]);
    write_contract(&root, "two.json", &mounted);
    assert_contract_refusal(&request, "inside.json");
    write_contract(&root, "inside.json", &invalid);
    assert_contract_refusal(&request, "inside.json");

    std::fs::rename(root.join("two.json"), root.join("unused.json")).unwrap();
    assert_contract_refusal(&request, "cannot read the contract two.json");

    let mut unsupported = empty_contract();
    unsupported["rules"] = json!([{
        "id": "SYMBOL", "kind": "forbidden_dependency", "source": "shop.a", "target": "shop.b",
        "target_symbol": "item", "include_type_checking": true,
        "rationale": "Keep the boundary.", "provenance": ["README.md"], "decided_by": "architect"
    }]);
    write_contract(&root, "two.json", &unsupported);
    assert_contract_refusal(&request, "SYMBOL");

    write_contract(&root, "two.json", &empty_contract());
    let before = COLLECTION_STARTS.get();
    let answered = crate::scan_answer(request.to_string().as_bytes()).unwrap();
    let frame: Value = serde_json::from_slice(&answered.frame).unwrap();
    assert_eq!(frame["system"]["parts"].as_array().unwrap().len(), 2);
    assert_eq!(COLLECTION_STARTS.get(), before + 2);
}

#[test]
fn invalid_contracts_do_not_start_a_collector() {
    let root = repository("invalid-before-collector");
    for (field, value, expected) in [
        (
            "rules",
            serde_json::json!([{"kind": "unknown_rule"}]),
            "rules[0].kind",
        ),
        (
            "declarations",
            serde_json::json!({"window_approvals": []}),
            "window_approvals",
        ),
        ("components", json!([mount("missing.json")]), "missing.json"),
    ] {
        let mut contract = empty_contract();
        contract[field] = value;
        write_contract(&root, "architecture-contract.json", &contract);
        assert_contract_refusal(&request(&root), expected);
    }
}

#[test]
fn a_parse_work_refusal_is_exit_two_without_frame_bytes() {
    let root = repository("parse-work");
    let contract = serde_json::json!({
        "schema_version": "3.26.0", "components": [], "rules": []
    });
    std::fs::write(
        root.join("architecture-contract.json"),
        contract.to_string(),
    )
    .unwrap();
    let text = format!("{}0{};", "(".repeat(50_000), ")".repeat(50_000));
    std::fs::write(root.join("src/deep.ts"), text).unwrap();
    let mut out = Vec::new();
    let (code, reason) = crate::write_response(
        crate::scan_answer,
        request(&root).to_string().as_bytes(),
        &mut out,
    );
    assert_eq!(code, 2, "{reason:?}");
    let reason: serde_json::Value = serde_json::from_str(&reason.unwrap().to_string()).unwrap();
    assert_eq!(reason["kind"], "parse_work_limit");
    assert!(out.is_empty());
}

#[test]
fn refused_rules_do_not_start_any_collector() {
    let root = repository("refusal-before-collector");
    let contract = serde_json::json!({
        "schema_version": "2.1.0",
        "components": [],
        "rules": [{
            "id": "REFUSED",
            "kind": "allowed_dependency",
            "source": "app.a",
            "target": "app.b",
            "rationale": "The rule is not supported.",
            "provenance": ["README.md"],
            "decided_by": "architect"
        }]
    });
    std::fs::write(
        root.join("architecture-contract.json"),
        contract.to_string(),
    )
    .unwrap();
    for language in ["python", "typescript", "dart", "rust"] {
        std::fs::write(
            root.join("archkeel.toml"),
            format!(
                "[scan]\nlanguage = \"{language}\"\nroots = [\"src\"]\nnamespace = \"app\"\ncontract = \"architecture-contract.json\"\n"
            ),
        )
        .unwrap();
        let before = COLLECTION_STARTS.get();
        let mut out = Vec::new();
        let (code, reason) = crate::write_response(
            crate::scan_answer,
            request(&root).to_string().as_bytes(),
            &mut out,
        );
        assert_eq!(code, 2, "{language}: {reason:?}");
        let reason = reason.unwrap().to_string();
        assert!(reason.contains("REFUSED"), "{language}: {reason}");
        assert!(
            reason.contains("allowed_dependency"),
            "{language}: {reason}"
        );
        assert!(
            reason.contains("requires and public"),
            "{language}: {reason}"
        );
        assert!(out.is_empty(), "{language}");
        assert_eq!(COLLECTION_STARTS.get(), before, "{language}");
    }
}

#[test]
fn retired_context_roots_do_not_start_a_collector() {
    let root = repository("retired-context-roots");
    let before = COLLECTION_STARTS.get();
    for field in ["context_roots", "context_roots_provenance"] {
        let contract = serde_json::json!({
            "schema_version": "2.2.0",
            "components": [],
            "rules": [],
            "declarations": {(field): []}
        });
        std::fs::write(
            root.join("architecture-contract.json"),
            contract.to_string(),
        )
        .unwrap();
        let mut out = Vec::new();
        let (code, reason) = crate::write_response(
            crate::scan_answer,
            request(&root).to_string().as_bytes(),
            &mut out,
        );
        assert_eq!(code, 2, "{reason:?}");
        assert!(reason.unwrap().to_string().contains(field));
        assert!(out.is_empty());
        assert_eq!(COLLECTION_STARTS.get(), before);
    }
}

#[test]
fn retired_items_in_a_mount_do_not_start_a_collector() {
    let root = repository("retired-items-in-mount");
    let contract = serde_json::json!({
        "schema_version": "2.2.0",
        "components": [{
            "id": "C-A", "label": "a", "packages": ["app.a"],
            "responsibilities": ["Own a."], "forbidden_responsibilities": [],
            "provenance": ["README.md"], "inside": "inside.json"
        }],
        "rules": []
    });
    std::fs::write(
        root.join("architecture-contract.json"),
        contract.to_string(),
    )
    .unwrap();
    let before = COLLECTION_STARTS.get();
    for (name, inside) in [
        (
            "context_roots",
            serde_json::json!({
                "schema_version": "2.2.0", "components": [], "rules": [],
                "declarations": {"context_roots": ["app"]}
            }),
        ),
        (
            "boundary_types",
            serde_json::json!({
                "schema_version": "2.2.0", "components": [],
                "rules": [{"kind": "boundary_types"}]
            }),
        ),
    ] {
        std::fs::write(root.join("inside.json"), inside.to_string()).unwrap();
        let mut out = Vec::new();
        let (code, reason) = crate::write_response(
            crate::scan_answer,
            request(&root).to_string().as_bytes(),
            &mut out,
        );
        assert_eq!(code, 2, "{reason:?}");
        let reason = reason.unwrap().to_string();
        assert!(reason.contains(name), "{reason}");
        assert!(reason.contains("inside.json"), "{reason}");
        assert!(out.is_empty());
        assert_eq!(COLLECTION_STARTS.get(), before);
    }
}
