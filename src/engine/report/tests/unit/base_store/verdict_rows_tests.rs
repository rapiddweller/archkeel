// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::*;
use crate::base_store::{build_verification_tables, BaseStoreContext, ContractComponentInfo};

#[test]
fn base_keeps_review_evidence_separate_from_published_premises() {
    use archkeel_contract::DecidedBy;
    use archkeel_eval::{Conformity, RulePremise, RunScope, WindowDecision};

    use crate::assumed::{Premise, Premises};
    use crate::rule_publication::RulePublication;
    use crate::verification::{Run, Verification};

    let approved = |pattern: &str| {
        Premise::of(&RulePremise::Approved(WindowDecision {
            premise_id: "P1".into(),
            pattern_id: pattern.into(),
            decided_by: DecidedBy::Architect,
            authored_by: DecidedBy::Agent,
            approved_by: "reviewer".into(),
        }))
    };
    let external = Premise::of(&RulePremise::ExternalUser {
        symbol: "app.api:serve".into(),
        digest: "b".repeat(64),
        revision: "a".repeat(40),
        approved_by: "reviewer".into(),
    });
    let rows = BTreeMap::from([
        ("R1".into(), vec![approved("A"), approved("B")]),
        (
            "R2".into(),
            vec![external, Premise::of(&RulePremise::ExactSource("m".into()))],
        ),
    ]);
    let publication = RulePublication {
        rules: rows
            .keys()
            .map(|id: &String| {
                (
                    id.clone(),
                    ("architecture".into(), Conformity::ConditionalPass),
                )
            })
            .collect(),
        premises: Premises::of(rows, None, BTreeMap::new(), BTreeMap::new()),
        ..RulePublication::default()
    };
    let empty = BTreeMap::new();
    let empty_holds = BTreeMap::new();
    let run = Run {
        status: Conformity::ConditionalPass,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &empty,
        holds: &empty_holds,
        assumption: None,
        excluded_sources: &[],
    };
    let parts = Map::from_iter([
        ("mode".into(), json!("verification")),
        ("topology".into(), json!({"components": [], "edges": []})),
    ]);
    let verification = Verification::of(&run, &parts).unwrap();
    let frame = crate::engine_frame::write(
        serde_json::to_value(&publication),
        Ok(json!({})),
        &parts,
        verification,
    )
    .unwrap();
    let tables = crate::prepare_base_store(&frame, &BaseStoreContext::default()).unwrap();
    let doc = frame.into_document();
    assert_eq!(tables.rule_premise.len(), 4);
    for (index, row) in tables.rule_premise.iter().enumerate() {
        let body: Value = serde_json::from_str(&row.body_json).unwrap();
        let seq = usize::try_from(row.seq).unwrap();
        assert_eq!(body, doc["premises"][&row.rule][seq]);
        let flat = &doc["verification"]["premises"][index];
        assert_eq!(row.rule, flat["rule"]);
        assert_eq!(row.premise_id.as_deref(), flat["premise_id"].as_str());
        assert_eq!(row.kind.as_deref(), flat["kind"].as_str());
    }
    let summary = tables.verification_summary.unwrap();
    let view: Value = serde_json::from_str(&summary.verdict_view_json.unwrap()).unwrap();
    assert_eq!(
        view["published"]["premises"],
        doc["verification"]["premises"]
    );
}

#[test]
fn target_holds_link_only_unambiguous_part_qualified_evidence() {
    let doc = json!({
        "verification": {"status": "UNKNOWN", "findings": []},
        "coverage": [{"part": "one"}, {"part": "two"}],
        "locations": {
            "safe": {"path": "a.py", "line": 4, "end_line": 6, "column": 2},
            "shared": {"path": "b.py", "line": 5},
            "unqualified": {"path": "c.py", "line": 6},
            "foreign": {"path": "d.py", "line": 7}
        },
        "topology": {
            "complete": false, "truncated": false, "total": {"edges": 1},
            "target_holds": {"total": 7, "truncated": true, "items": [
                {"fact_id": "I", "source": "a", "part": "one",
                 "evidence_total": 10, "evidence_truncated": true, "evidence": [
                     {"id": "safe", "part": "one"}, {"id": "shared", "part": "one"},
                     {"id": "unqualified"}, {"id": "foreign", "part": "two"},
                     {"id": "missing", "part": "one"}
                 ]},
                {"fact_id": "I", "source": "a", "part": "two",
                 "evidence_total": 1, "evidence_truncated": false,
                 "evidence": [{"id": "shared", "part": "two"}]}
            ]}
        }
    });
    let context = BaseStoreContext {
        file_digests: BTreeMap::from([("a.py".to_owned(), "c".repeat(64))]),
        ..BaseStoreContext::default()
    };
    let tables = build_verification_tables(doc.as_object().unwrap(), &context).unwrap();
    let holds = &tables.topology_target_hold;
    assert_eq!(holds.len(), 2);
    assert_eq!(
        (holds[0].evidence_total, holds[0].evidence_truncated),
        (10, 1)
    );
    let evidence: Vec<Value> = serde_json::from_str(&holds[0].evidence_json).unwrap();
    assert_eq!(evidence.len(), 5);
    assert_eq!(evidence[0]["location"], json!({"path": "a.py", "line": 4}));
    assert!(evidence[1..].iter().all(|e| e["location"].is_null()));
    let other: Vec<Value> = serde_json::from_str(&holds[1].evidence_json).unwrap();
    assert!(other[0]["location"].is_null());
    assert_eq!(tables.location.len(), 1);
    let site = &tables.location[0];
    assert_eq!((site.line, site.end_line, site.col), (4, Some(6), Some(2)));
    assert_eq!(tables.source_file[0].file_id, site.file_id);
    assert_eq!(tables.source_file[0].digest, Some("c".repeat(64)));
    let summary = tables.verification_summary.unwrap();
    assert_eq!(summary.truncated, Some(false));
    let view: Value = serde_json::from_str(&summary.verdict_view_json.unwrap()).unwrap();
    assert_eq!(view["topology_total"], json!({"edges": 1}));
    assert_eq!(view["target_holds"], json!({"total": 7, "truncated": true}));
}

#[test]
fn incomplete_indirect_inventory_keeps_the_observed_window() {
    let window = json!({"window_id": "W1", "site": {"caller": "app.run"}, "approval": null});
    let doc = json!({
        "verification": {"status": "UNKNOWN", "findings": []},
        "topology": {},
        "indirect_calls": {"complete": false, "windows": [window]}
    });
    let tables =
        build_verification_tables(doc.as_object().unwrap(), &BaseStoreContext::default()).unwrap();
    assert_eq!(tables.indirect_call.len(), 1);
    let body: Value = serde_json::from_str(&tables.indirect_call[0].body_json).unwrap();
    assert_eq!(body, window);
}

#[test]
fn scope_inventory_keeps_all_causes_and_its_own_completeness() {
    for (second, complete) in [("B", true), ("C", true), ("C", false)] {
        let doc = json!({
            "verification": {"status": "UNKNOWN", "scope": "first gap", "findings": []},
            "topology": {},
            "scope_holds": {"INVENTORY": {"complete": complete, "count": 2, "holds": [
                {"kind": "other", "cause": "first gap"},
                {"kind": "scoped_gaps", "id": second, "cause": "second gap",
                 "link": {"kind": "door", "rule": "PRIVATE"}}
            ]}}
        });
        let tables =
            build_verification_tables(doc.as_object().unwrap(), &BaseStoreContext::default())
                .unwrap();
        let summary = tables.verification_summary.unwrap();
        assert_eq!(summary.scope_holds, Some(false));
        let view: Value = serde_json::from_str(&summary.verdict_view_json.unwrap()).unwrap();
        assert_eq!(view["published"]["scope_holds"], doc["scope_holds"]);
    }
}

#[test]
fn truncated_target_holds_keep_their_total_without_a_delivered_item() {
    let doc = json!({
        "verification": {"status": "UNKNOWN", "findings": []},
        "topology": {"target_holds": {"total": 2, "truncated": true, "items": []}}
    });
    let tables =
        build_verification_tables(doc.as_object().unwrap(), &BaseStoreContext::default()).unwrap();
    assert!(tables.topology_target_hold.is_empty());
    let summary = tables.verification_summary.unwrap();
    let view: Value = serde_json::from_str(&summary.verdict_view_json.unwrap()).unwrap();
    assert_eq!(view["target_holds"], json!({"total": 2, "truncated": true}));
}

#[test]
fn finding_owners_follow_the_unwrapped_topology_and_retain_coverage() {
    let doc = json!({
        "contract_revision": "rev",
        "topology": {
            "components": [{"id": "root"}, {"id": "inner"}],
            "complete": false, "truncated": true, "total": 3
        },
        "rules": {"R1": ["architecture", "FAIL"]},
        "verification": {"findings": [{"rule": "R1", "members": ["root", "inner"]}]}
    });
    let context = BaseStoreContext {
        contract_revision: Some("rev".into()),
        contract_components: vec![
            ContractComponentInfo {
                id: "root".into(),
                path: String::new(),
                parent: None,
                name: "Root".into(),
            },
            ContractComponentInfo {
                id: "inner".into(),
                path: "src".into(),
                parent: Some("root".into()),
                name: "Inner".into(),
            },
        ],
        ..BaseStoreContext::default()
    };
    let tables =
        build_verification_tables(doc.as_object().expect("frame"), &context).expect("rows");
    let finding = tables.violation.first().expect("finding");
    let body: Value = serde_json::from_str(&finding.body_json).expect("body");
    assert_eq!(body["components"], json!(["inner"]));
    let summary = tables.verification_summary.expect("summary");
    assert_eq!(summary.complete, Some(false));
    assert_eq!(summary.truncated, Some(true));
    assert_eq!(summary.total, Some(3));
}

#[test]
fn approved_premises_and_declared_reach_populate_verdict_views_and_rule_rows() {
    let doc: Map<String, Value> = serde_json::from_value(json!({
        "status": "CONDITIONAL_PASS",
        "rules": { "R1": ["architecture", "CONDITIONAL_PASS"], "R2": ["architecture", "FAIL"] },
        "premises": { "R1": [
            { "kind": "approved_window", "subject": "P1", "approval": { "premise_id": "P1", "decided_by": "architect" } },
            { "kind": "exact_source", "subject": "mod.allow" }
        ] },
        "fail_from_declared_reach": { "R2": ["D-1"] },
        "verification": { "counts": { "PASS": 0, "FAIL": 1, "UNKNOWN": 0, "CONDITIONAL_PASS": 1 }, "findings": [], "unknown": [] }
    }))
    .expect("doc");
    let (mut tables, mut extra, mut paths) = (BaseTables::default(), BTreeMap::new(), Vec::new());
    populate_verdict_and_findings(&doc, &Map::new(), None, &mut tables, &mut extra, &mut paths)
        .expect("ok");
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
