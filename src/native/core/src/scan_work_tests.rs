// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A refused verification carries a reason without a verdict.

use std::path::Path;

use serde_json::{json, Value};

use super::tests::{repository, request};
use super::COLLECTION_STARTS;

fn assert_refusal(request: &Value, subject: &str, expected: &str) -> String {
    let before = COLLECTION_STARTS.get();
    let mut out = Vec::new();
    let (code, reason) =
        crate::write_response(crate::scan_answer(request.to_string().as_bytes()), &mut out);
    assert_eq!(code, 3, "{expected}: {reason:?}");
    assert!(reason.is_none(), "{reason:?}");
    let response: Value = serde_json::from_slice(&out).unwrap();
    let frame = &response["frame"];
    assert_eq!(frame["mode"], "verification");
    assert_eq!(frame["outcome"], "refused");
    assert!(frame.get("status").is_none());
    assert!(frame.get("rules").is_none());
    let reason = frame["reason"].as_str().unwrap();
    assert!(
        reason.contains(subject) && reason.contains(expected),
        "{reason}"
    );
    assert_eq!(COLLECTION_STARTS.get(), before, "{reason}");
    reason.to_owned()
}

pub(super) fn write_contract(root: &Path, path: &str, body: &Value) {
    std::fs::write(root.join(path), body.to_string()).unwrap();
}
fn assert_discovery_frame(frame: &Value) {
    assert_eq!(frame["mode"], "discovery");
    assert_eq!(frame["outcome"], "completed");
    assert!(frame.get("status").is_none());
    assert!(frame.get("rules").is_none());
    assert!(frame.get("contract_digest").is_none());
    assert!(frame["explorer"][0]["files"]
        .as_array()
        .is_some_and(|files| !files.is_empty()));
    let coverage = &frame["coverage"][0];
    assert_eq!(
        coverage["source_observations"]["files"],
        frame["explorer"][0]["files"]
    );
    assert_eq!(coverage["states"]["source_calls"], "unsupported");
    assert_eq!(coverage["linked"], true);
    assert!(coverage["source_digest"].is_string());
    assert!(coverage["inputs"]
        .as_array()
        .is_some_and(|inputs| !inputs.is_empty()));
}

#[test]
fn discovery_without_a_contract_retains_observations_and_cannot_satisfy_verification() {
    let root = repository("discovery-without-contract");
    let before = COLLECTION_STARTS.get();
    let request = request(&root);
    std::fs::rename(root.join(".archkeel.json"), root.join("unused.json")).unwrap();
    let reason = assert_refusal(&request, "contract", "cannot read the contract");
    assert!(
        reason.contains(archkeel_collect::migration::MIGRATION_HINT),
        "{reason}"
    );

    let mut discovery = request;
    discovery["mode"] = json!("discovery");
    discovery["explorer"] = json!(true);
    let parses = archkeel_contract::testing::parse_count();
    let rules = archkeel_eval::testing::rule_execution_count();
    let answer = crate::scan_answer(discovery.to_string().as_bytes()).unwrap();
    let frame = Value::Object(answer.frame);
    assert_discovery_frame(&frame);
    assert_eq!(COLLECTION_STARTS.get(), before + 1);
    assert_eq!(archkeel_contract::testing::parse_count(), parses);
    assert_eq!(archkeel_eval::testing::rule_execution_count(), rules);
}

/// A root node without rules.
pub(super) fn empty_contract() -> Value {
    archkeel_contract::testing::node("app")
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
            "requires",
            json!([{"component": "ghost", "rationale": "Use it.", "through": []}]),
            "ghost",
        ),
    ] {
        let mut contract = empty_contract();
        contract[field] = value;
        write_contract(&root, ".archkeel.json", &contract);
        assert_refusal(&request(&root), "contract", expected);
    }
}
#[test]
fn a_parse_work_refusal_has_no_verdict_or_partial_evidence() {
    let root = repository("parse-work");
    std::fs::write(root.join(".archkeel.json"), empty_contract().to_string()).unwrap();
    let text = format!("{}0{};", "(".repeat(50_000), ")".repeat(50_000));
    std::fs::write(root.join("src/deep.ts"), text).unwrap();
    let mut out = Vec::new();
    let (code, reason) = crate::write_response(
        crate::scan_answer(request(&root).to_string().as_bytes()),
        &mut out,
    );
    assert_eq!(code, 3, "{reason:?}");
    assert!(reason.is_none());
    let response: Value = serde_json::from_slice(&out).unwrap();
    let frame = &response["frame"];
    assert_eq!(frame["outcome"], "refused");
    assert_eq!(frame["refusal_kind"], "parse_work_limit");
    assert!(frame["reason"].as_str().unwrap().contains("deep.ts"));
    assert!(frame.get("status").is_none());
    assert!(frame.get("collection_gaps").is_none());
}
#[test]
fn refused_rules_do_not_start_any_collector() {
    let root = repository("refusal-before-collector");
    let mut contract = empty_contract();
    contract["rules"] = serde_json::json!([{
        "id": "REFUSED",
        "kind": "allowed_dependency",
        "source": "app.a",
        "target": "app.b",
        "rationale": "The rule is not supported.",
        "provenance": ["README.md"],
        "decided_by": "architect"
    }]);
    std::fs::write(root.join(".archkeel.json"), contract.to_string()).unwrap();
    for language in ["python", "typescript", "dart", "rust"] {
        std::fs::write(
            root.join("archkeel.toml"),
            format!("[scan]\nlanguage = \"{language}\"\nroots = [\"src\"]\nnamespace = \"app\"\n"),
        )
        .unwrap();
        let reason = assert_refusal(&request(&root), "contract", "allowed_dependency");
        assert!(reason.contains("REFUSED"), "{language}: {reason}");
        assert!(
            reason.contains("requires and public"),
            "{language}: {reason}"
        );
    }
}

#[test]
fn retired_items_in_the_root_do_not_start_a_collector() {
    let root = repository("retired-items");
    let request = request(&root);
    let mut cases = Vec::new();
    for field in ["role", "namespace", "capability_id"] {
        let mut contract = empty_contract();
        contract[field] = Value::Null;
        cases.push((field, contract));
    }
    for field in [
        "spot_owners",
        "paths",
        "modules",
        "public_commands",
        "review_scopes",
        "capabilities",
        "context_roots",
        "context_roots_provenance",
        "window_approvals",
    ] {
        let mut contract = empty_contract();
        contract["declarations"] = json!({(field): []});
        cases.push((field, contract));
    }
    for field in [
        "authored_by",
        "decided_by",
        "approved_by",
        "premise_id",
        "path",
        "entry_digest",
    ] {
        let mut contract = empty_contract();
        contract["declarations"] = json!({"trojan_horse_reach": [{(field): "old"}]});
        cases.push(("trojan_horse_reach approvals are retired", contract));
    }
    let mut retired_rule = empty_contract();
    retired_rule["rules"] = json!([{"kind": "boundary_types"}]);
    cases.push(("boundary_types", retired_rule));

    for (expected, body) in cases {
        write_contract(&root, ".archkeel.json", &body);
        assert_refusal(&request, "contract", expected);
    }
}
