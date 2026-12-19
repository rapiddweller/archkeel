// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::*;

#[test]
fn approved_premises_and_declared_reach_populate_verdict_views_and_rule_rows() {
    let doc: Map<String, Value> = serde_json::from_value(json!({
        "status": "CONDITIONAL_PASS",
        "rules": { "R1": ["architecture", "CONDITIONAL_PASS"], "R2": ["architecture", "FAIL"] },
        "premises": { "rules": { "R1": [
            { "kind": "approved_window", "subject": "P1", "approval": { "premise_id": "P1", "decided_by": "architect" } },
            { "kind": "exact_source", "subject": "mod.allow" }
        ] } },
        "fail_from_declared_reach": { "R2": ["D-1"] },
        "verification": { "counts": { "PASS": 0, "FAIL": 1, "UNKNOWN": 0, "CONDITIONAL_PASS": 1 }, "findings": [], "unknown": [] }
    }))
    .expect("doc");
    let (mut tables, mut extra, mut paths) = (BaseTables::default(), BTreeMap::new(), Vec::new());
    populate_verdict_and_findings(&doc, &mut tables, &mut extra, &mut paths).expect("ok");
    let raw = tables
        .verification_summary
        .as_ref()
        .and_then(|s| s.verdict_view_json.as_deref())
        .expect("view");
    let v_view: Value = serde_json::from_str(raw).expect("json");
    assert_eq!(v_view["premise_ids"], json!(["P1"]));
    assert!(v_view["label"]
        .as_str()
        .unwrap_or("")
        .contains("under premise P1; also under mod.allow"));
    let r2 = tables
        .rule_verdict
        .iter()
        .find(|r| r.id == "R2")
        .expect("R2");
    assert_eq!(
        r2.fail_from_declared_reach_json.as_deref(),
        Some(r#"["D-1"]"#)
    );
}
