// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A parse-work refusal writes no frame, even after another file gave facts.

use super::tests::{repository, request};
use super::COLLECTION_STARTS;

#[test]
fn invalid_contracts_do_not_start_a_collector() {
    let root = repository("invalid-before-collector");
    let missing = serde_json::json!({
        "id": "C-A", "label": "a", "packages": ["shop.a"],
        "responsibilities": ["Own a."], "forbidden_responsibilities": [],
        "provenance": ["README.md"], "inside": "missing.json"
    });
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
        ("components", serde_json::json!([missing]), "missing.json"),
    ] {
        let mut contract = serde_json::json!({
            "schema_version": "3.26.0", "components": [], "rules": []
        });
        contract[field] = value;
        std::fs::write(
            root.join("architecture-contract.json"),
            contract.to_string(),
        )
        .unwrap();
        let before = COLLECTION_STARTS.get();
        let mut out = Vec::new();
        let (code, reason) = crate::write_response(
            crate::scan_answer,
            request(&root).to_string().as_bytes(),
            &mut out,
        );
        assert_eq!(code, 2, "{reason:?}");
        let reason: serde_json::Value = serde_json::from_str(&reason.unwrap().to_string()).unwrap();
        assert_eq!(reason["kind"], "unsupported", "{reason}");
        assert_eq!(reason["subject"], "contract", "{reason}");
        assert!(
            reason["reason"].as_str().unwrap().contains(expected),
            "{reason}"
        );
        assert!(out.is_empty());
        assert_eq!(COLLECTION_STARTS.get(), before);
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
