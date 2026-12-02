// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A parse-work refusal writes no frame, even after another file gave facts.

use super::tests::{repository, request};

#[test]
fn a_parse_work_refusal_is_exit_two_without_frame_bytes() {
    let root = repository("parse-work");
    let text = format!("{}0{};", "(".repeat(50_000), ")".repeat(50_000));
    std::fs::write(root.join("src/deep.ts"), text).unwrap();
    let mut out = Vec::new();
    let (code, reason) = crate::respond_with(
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
    for language in ["python", "typescript", "rust"] {
        std::fs::write(
            root.join("archkeel.toml"),
            format!(
                "[scan]\nlanguage = \"{language}\"\nroots = [\"src\"]\nnamespace = \"app\"\ncontract = \"architecture-contract.json\"\n"
            ),
        )
        .unwrap();
        let before = archkeel_collect::steps();
        let mut out = Vec::new();
        let (code, reason) = crate::respond_with(
            crate::scan_answer,
            request(&root).to_string().as_bytes(),
            &mut out,
        );
        assert_eq!(code, 2, "{language}: {reason:?}");
        assert!(
            reason.unwrap().to_string().contains("REFUSED"),
            "{language}"
        );
        assert!(out.is_empty(), "{language}");
        assert_eq!(archkeel_collect::steps(), before, "{language}");
    }
}
