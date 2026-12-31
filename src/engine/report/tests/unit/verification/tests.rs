// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish the typed decisions that Eval supplies for conditional results.

use std::collections::BTreeMap;

use archkeel_contract::DecidedBy;
use archkeel_eval::{Conformity, RulePremise, RunScope, WindowDecision};
use serde_json::{json, Map, Value};

use crate::assumed::{Premise, Premises};
use crate::rule_publication::RulePublication;
use crate::verification::{Run, Verification};

static NO_REASONS: BTreeMap<String, archkeel_model::Reason> = BTreeMap::new();
static NO_HOLDS: BTreeMap<String, Vec<archkeel_model::Reason>> = BTreeMap::new();

fn decision() -> WindowDecision {
    WindowDecision {
        premise_id: "P-WINDOW".to_owned(),
        decided_by: DecidedBy::Architect,
        authored_by: DecidedBy::Agent,
        approved_by: "architect".to_owned(),
        pattern_id: "REVIEW-1".to_owned(),
    }
}

fn published(with_premise: bool) -> Value {
    let mut publication = RulePublication::default();
    publication.builtin_checks.insert("WINDOWS".to_owned());
    publication.declared_rules.insert("CYCLES".to_owned());
    publication.rules.insert(
        "WINDOWS".to_owned(),
        ("windows_accepted".to_owned(), Conformity::ConditionalPass),
    );
    publication.rules.insert(
        "CYCLES".to_owned(),
        ("no_component_cycles".to_owned(), Conformity::Pass),
    );
    let premises = if with_premise {
        let row = Premise::of(&RulePremise::Approved(decision()));
        BTreeMap::from([("WINDOWS".to_owned(), vec![row])])
    } else {
        BTreeMap::new()
    };
    publication.premises = Premises::of(premises, None, BTreeMap::new(), BTreeMap::new());
    let parts = json!({"mode": "verification", "contract_digest": "d"});
    let Value::Object(parts): Value = parts else {
        return Value::Null;
    };
    let run = Run {
        status: Conformity::ConditionalPass,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let result = Verification::of(&run, &Map::from_iter(parts)).expect("valid verification parts");
    serde_json::to_value(result).unwrap_or(Value::Null)
}

#[test]
fn an_approved_premise_makes_a_conditional_pass_that_names_its_deciders() {
    let result = published(true);
    assert_eq!(result["status"], "CONDITIONAL_PASS");
    assert_eq!(result["counts"]["CONDITIONAL_PASS"], 1);
    assert_eq!(result["counts"]["PASS"], 1);
    let rows = result["premises"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["rule"], "WINDOWS");
    assert_eq!(rows[0]["premise_id"], "P-WINDOW");
    assert_eq!(rows[0]["decided_by"], "architect");
    assert_eq!(rows[0]["authored_by"], "agent");
    assert_eq!(rows[0]["approved_by"], "architect");
}

/// The mutation: drop the premise and the same rule has no premise row, so the check above fails.
#[test]
fn without_its_premise_the_row_has_nothing_to_show() {
    let result = published(false);
    assert!(result["premises"].as_array().unwrap().is_empty());
}

fn grouped(reasons: &[(&str, &str)]) -> Value {
    let gaps: Vec<Value> = reasons
        .iter()
        .enumerate()
        .map(|(n, (kind, reason))| {
            json!({"id": format!("G{n}"), "kind": kind, "reason": reason, "evidence": [format!("E{n}")]})
        })
        .collect();
    let places: Map<String, Value> = (0..reasons.len())
        .map(|n| {
            (
                format!("E{n}"),
                json!({"path": format!("src/m{n}.ts"), "line": n + 1}),
            )
        })
        .collect();
    let parts = json!({"mode": "verification", "collection_gaps": gaps, "locations": places});
    let publication = RulePublication::default();
    let run = Run {
        status: Conformity::Unknown,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let Value::Object(parts) = parts else {
        return Value::Null;
    };
    let result = Verification::of(&run, &parts).expect("valid verification parts");
    serde_json::to_value(result).unwrap_or(Value::Null)
}

#[test]
fn collection_gaps_are_grouped_by_kind_and_cause_largest_first() {
    let mut rows = vec![("source_resolution_gap", "dynamic_import: a"); 2];
    rows.extend(vec![("source_resolution_gap", "Unresolved module: ./x"); 5]);
    rows.push(("import_system_change", "other"));
    let result = grouped(&rows);
    let groups = result["gap_groups"].as_array().unwrap();
    assert_eq!(groups[0]["kind"], "source_resolution_gap");
    assert_eq!(groups[0]["count"], 7);
    let causes = groups[0]["causes"].as_array().unwrap();
    assert_eq!(causes[0]["cause"], "Unresolved module");
    assert_eq!(causes[0]["count"], 5);
    assert_eq!(causes[0]["example_locations"][0]["path"], "src/m2.ts");
    assert_eq!(causes[1]["cause"], "dynamic_import");
    assert_eq!(groups[1]["kind"], "import_system_change");
    // The count of the groups is the count of the gaps: nothing is dropped or counted twice.
    assert_eq!(result["gaps_count"], 8);
}

#[test]
fn imports_of_missing_packages_are_counted_by_package_and_paths_are_no_package() {
    let mut rows = vec![("source_resolution_gap", "Unresolved module: react"); 3];
    rows.extend(vec![
        (
            "source_resolution_gap",
            "Unresolved module: @tanstack/react-query/build"
        );
        2
    ]);
    rows.push(("source_resolution_gap", "Unresolved module: ./local"));
    let result = grouped(&rows);
    let found = &result["missing_packages"];
    assert_eq!(found["count"], 5);
    assert_eq!(found["packages"][0]["name"], "react");
    assert_eq!(found["packages"][1]["name"], "@tanstack/react-query");
    assert_eq!(
        grouped(&[("source_resolution_gap", "Unresolved module: ../up")])["missing_packages"],
        Value::Null
    );
}

#[test]
fn malformed_verification_parts_return_explicit_error_and_non_verification_returns_none() {
    let publication = RulePublication::default();
    let run = Run {
        status: Conformity::Pass,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let discovery = json!({"mode": "discovery", "locations": "ignored"})
        .as_object()
        .cloned()
        .unwrap();
    assert!(Verification::of(&run, &discovery).unwrap().is_none());

    let malformed = json!({"mode": "verification", "locations": "not-a-map"})
        .as_object()
        .cloned()
        .unwrap();
    assert!(matches!(
        Verification::of(&run, &malformed),
        Err(ref message) if message.contains("malformed verification parts")
    ));
}

#[test]
fn cycle_finding_publishes_directed_path_order_not_sorted_members() {
    use crate::violation_detail::ViolationDetail;
    use archkeel_eval::{CycleStep, Cyclic, Violation};

    let hop = |from: &str, to: &str, ev: &str| CycleStep {
        possible: false,
        from: from.to_owned(),
        to: to.to_owned(),
        from_component: None,
        to_component: None,
        imports: vec![format!("IMP-{ev}")],
        evidence: vec![ev.to_owned()],
    };
    let cycle = Cyclic {
        id: "VIO-C1".to_owned(),
        rule: "CYCLES".to_owned(),
        members: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
        facts: vec![
            "IMP-E1".to_owned(),
            "IMP-E2".to_owned(),
            "IMP-E3".to_owned(),
        ],
        evidence: vec!["E1".to_owned(), "E2".to_owned(), "E3".to_owned()],
        edges: None,
        path: vec![
            hop("a", "c", "PATH"),
            hop("c", "b", "E2"),
            hop("b", "a", "E3"),
        ],
    };
    let empty_path_cycle = Cyclic {
        id: "VIO-C2".to_owned(),
        path: Vec::new(),
        ..cycle.clone()
    };
    let mut publication = RulePublication::default();
    publication.builtin_checks.insert("WINDOWS".to_owned());
    publication.declared_rules.insert("CYCLES".to_owned());
    publication.rules.insert(
        "CYCLES".to_owned(),
        ("no_component_cycles".to_owned(), Conformity::Fail),
    );
    let model = crate::run_tests::model(&crate::run_tests::contract(&[]), true);
    publication.details.insert(
        "CYCLES".to_owned(),
        vec![
            ViolationDetail::of(&Violation::Cycle(Box::new(cycle)), Some(&model)),
            ViolationDetail::of(&Violation::Cycle(Box::new(empty_path_cycle)), Some(&model)),
        ],
    );
    let parts = Map::from_iter([("mode".into(), json!("verification"))]);
    let run = Run {
        status: Conformity::Fail,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    let findings = result["findings"].as_array().unwrap();
    assert_eq!(
        findings[0]["fact_ids"],
        json!(["IMP-E1", "IMP-E2", "IMP-E3"])
    );
    assert_eq!(findings[0]["source"], "a -> c -> b");
    assert_eq!(findings[0]["target"], "a");
    assert_eq!(findings[0]["members"], json!(["a", "b", "c"]));
    assert_eq!(findings[1]["source"], "cycle among a, b, c");
    assert_eq!(findings[1]["target"], Value::Null);
}

#[test]
fn published_counts_distinguish_declared_rules_builtin_checks_and_rule_origins() {
    let mut publication = RulePublication {
        declared_rules: ["DECL-FAIL", "DECL-GAP", "DECL-PASS"]
            .map(str::to_owned)
            .into(),
        builtin_checks: ["FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED"]
            .map(str::to_owned)
            .into(),
        ..RulePublication::default()
    };
    publication.rules.insert(
        "DECL-PASS".to_owned(),
        ("no_component_cycles".to_owned(), Conformity::Pass),
    );
    publication.rules.insert(
        "DECL-FAIL".to_owned(),
        ("complete_requires".to_owned(), Conformity::Fail),
    );
    publication.rules.insert(
        "FIXED-RUNTIME-LOAD".to_owned(),
        ("fixed_runtime_load".to_owned(), Conformity::Pass),
    );
    publication.rules.insert(
        "WINDOWS-ACCEPTED".to_owned(),
        ("windows_accepted".to_owned(), Conformity::ConditionalPass),
    );
    // DECL-GAP has a contract gap, so it is declared but has no evaluated verdict row.
    let parts = Map::from_iter([
        ("mode".into(), json!("verification")),
        (
            "gaps".into(),
            json!([{"kind": "contract_gap", "subject": "DECL-GAP", "reason": "unsupported declared rule"}]),
        ),
    ]);
    let run = Run {
        status: Conformity::Fail,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    let declared = result["declared_rules_count"].as_u64().unwrap();
    let builtin = result["builtin_checks_count"].as_u64().unwrap();
    let evaluated = result["evaluated_rules_count"].as_u64().unwrap();
    assert_eq!(declared, 3);
    assert_eq!(builtin, 2);
    assert_eq!(evaluated, 4);
    assert!(declared > evaluated - builtin);
    assert_eq!(result["gaps_count"], 1);

    let origins: BTreeMap<String, String> = result["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["id"].as_str().unwrap().to_owned(),
                row["origin"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        origins,
        BTreeMap::from([
            ("DECL-FAIL".to_owned(), "declared".to_owned()),
            ("DECL-PASS".to_owned(), "declared".to_owned()),
            ("FIXED-RUNTIME-LOAD".to_owned(), "built_in".to_owned()),
            ("WINDOWS-ACCEPTED".to_owned(), "built_in".to_owned()),
        ])
    );
}

#[test]
fn declared_rules_count_does_not_fall_back_to_evaluated_rules_len() {
    let mut publication = RulePublication::default();
    publication.rules.insert(
        "SYNTHETIC".into(),
        ("forbidden_dependency".into(), Conformity::Pass),
    );
    let parts = Map::from_iter([("mode".into(), json!("verification"))]);
    let run = Run {
        status: Conformity::Pass,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    assert_eq!(result["declared_rules_count"], 0);
    assert_eq!(result["builtin_checks_count"], 0);
    assert_eq!(result["evaluated_rules_count"], 1);
}

#[path = "finding_tests.rs"]
mod finding_tests;

#[test]
fn coverage_and_access_evidence_are_independent_of_rule_verdicts() {
    use crate::rule_publication::{AccessConformanceRow, AccessConformanceVerdict};
    let mut publication = RulePublication::default();
    publication
        .rules
        .insert("REQ".into(), ("complete_requires".into(), Conformity::Fail));
    let access = AccessConformanceRow {
        rule: "REQ".into(),
        verdict: AccessConformanceVerdict::Undecided,
        fact_id: None,
        evidence: vec!["E1".into()],
        source_component: "client".into(),
        target_component: "service".into(),
        observed_binding: None,
        contract_declaration: None,
        granted_operation: None,
        reason: Some("missing binding".into()),
    };
    publication.access_decisions = vec![
        AccessConformanceRow {
            evidence: Vec::new(),
            ..access.clone()
        },
        AccessConformanceRow {
            reason: Some("missing binding: producer detail: nested".into()),
            ..access.clone()
        },
        access.clone(),
        AccessConformanceRow {
            verdict: AccessConformanceVerdict::Covered,
            evidence: vec!["E2".into()],
            ..access
        },
    ];
    let run = Run {
        status: Conformity::Fail,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let read = |parts: Value| {
        serde_json::to_value(Verification::of(&run, parts.as_object().unwrap()).unwrap()).unwrap()
    };
    assert_eq!(read(json!({}))["coverage"], json!([]));
    let result = read(json!({
        "coverage": [{"part":"python", "snapshot":{}, "states": {
            "source":"partial", "windows":"complete", "source_calls":"not_requested"
        }}],
        "locations": {"E1":{"path":"use.py","line":11}}
    }));
    assert_eq!(result["status"], "FAIL");
    assert_eq!(result["counts"]["UNKNOWN"], 0);
    assert_eq!(result["coverage"][0]["states"]["source"], "partial");
    assert_eq!(result["undecided_accesses"], 3);
    assert_eq!(result["undecided_evidence_ids"], 1);
    check_access_group(&result);
    let complete = read(json!({"coverage": [{"snapshot":{}, "states":{
        "source":"complete", "windows":"complete", "source_calls":"complete"
    }}, {"snapshot":{}}]}));
    assert_eq!(complete["coverage"][0]["states"]["source"], "complete");
    assert!(complete["coverage"][1]["states"].is_null());
    assert_eq!(complete["undecided_accesses"], 3);
    assert_eq!(published(true)["applied_premises"], 1);
}

fn check_access_group(result: &Value) {
    let cause = &result["access_causes"][0];
    assert_eq!(cause["count"], 3);
    assert_eq!(cause["example"]["rule"], "REQ");
    assert_eq!(cause["example"]["reason"], "missing binding");
    assert_eq!(
        result["access_conformance"]["items"][1]["reason"],
        "missing binding: producer detail: nested"
    );
    assert_eq!(cause["example"]["evidence"], json!(["E1"]));
    assert_eq!(cause["locations"][0]["line"], 11);
}

#[test]
fn external_review_retains_its_own_identity_in_both_projections() {
    let row = Premise::of(&RulePremise::ExternalUser {
        symbol: "app.api:serve".to_owned(),
        digest: "b".repeat(64),
        revision: "a".repeat(40),
        approved_by: "reviewer".to_owned(),
    });
    let wire = serde_json::to_value(&row).unwrap();
    assert_eq!(wire["kind"], "external_user");
    assert!(wire.get("approval").is_none());
    assert_eq!(
        wire["external_review"],
        serde_json::json!({"revision": "a".repeat(40), "digest": "b".repeat(64), "approved_by": "reviewer"})
    );
    let rows = super::premises(&BTreeMap::from([("R1".to_owned(), vec![row])]));
    let flat = serde_json::to_value(rows).unwrap();
    assert_eq!(flat.as_array().unwrap().len(), 1);
    assert_eq!(flat[0]["rule"], "R1");
    assert_eq!(flat[0]["kind"], "external_user");
    assert_eq!(flat[0]["subject"], "app.api:serve");
    assert_eq!(flat[0]["premise_id"], "b".repeat(64));
    assert_eq!(flat[0]["approved_by"], "reviewer");
    assert!(flat[0]["authored_by"].is_null() && flat[0]["decided_by"].is_null());
}

#[test]
fn unknown_guidance_preserves_exact_first_action_strings() {
    use archkeel_facts::door::UnresolvedCause;
    use archkeel_model::{Cause, HeldImport, Incomplete, InterfaceGap, Reason};

    let site = |written_cause| HeldImport {
        gap: InterfaceGap::UnreadBinding,
        source: "app.a".to_owned(),
        target: "app.b".to_owned(),
        name: None,
        cause: None,
        written_cause,
        site_id: None,
        evidence: vec!["EVD-1".to_owned()],
    };
    let mut publication = RulePublication::default();
    let causes = BTreeMap::from([
        (
            "WRITTEN-CAUSE".to_owned(),
            Reason::from(Cause::WrittenSites(vec![site(Some(
                UnresolvedCause::ClosureCall,
            ))])),
        ),
        (
            "WRITTEN-NONE".to_owned(),
            Reason::from(Cause::WrittenSites(vec![site(None)])),
        ),
        (
            "ITEM-ROUTE".to_owned(),
            Reason::from(Cause::ItemRoute(Box::new(site(None)))),
        ),
        (
            "IMPORTS".to_owned(),
            Reason::Incomplete(Incomplete::UnknownImports(1)),
        ),
        (
            "FALLBACK".to_owned(),
            Reason::MissingInput(archkeel_model::Input::Reply),
        ),
    ]);
    for rule in causes.keys() {
        publication.rules.insert(
            rule.clone(),
            ("complete_requires".to_owned(), Conformity::Unknown),
        );
    }
    let parts = Map::from_iter([
        ("mode".into(), json!("verification")),
        (
            "explain".into(),
            json!({
                "blockers": [
                    {
                        "kind": "unresolved_import",
                        "id": "IMP-1",
                        "route": {"source": "a", "target": "b"},
                        "rules": ["IMPORTS"]
                    }
                ]
            }),
        ),
    ]);
    let run = Run {
        status: Conformity::Unknown,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &causes,
        holds: &NO_HOLDS,
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    let guidance: BTreeMap<String, String> = result["unknown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["rule"].as_str().unwrap().to_owned(),
                row["guidance"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        guidance["WRITTEN-CAUSE"],
        "Inspect the compiler binding for this written site."
    );
    assert_eq!(
        guidance["WRITTEN-NONE"],
        "Inspect the binding and the route of this written site."
    );
    assert_eq!(
        guidance["ITEM-ROUTE"],
        "Provide the missing route evidence for the import."
    );
    assert_eq!(
        guidance["IMPORTS"],
        "Provide the missing input for the referring site."
    );
    assert_eq!(
        guidance["FALLBACK"],
        "Resolve the named blocker and run the scan again."
    );
}
