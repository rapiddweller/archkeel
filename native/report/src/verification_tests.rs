// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A CONDITIONAL PASS at the Rust level. No contract can prove a human approval today, so no run
//! produces a decision: the test builds the approved decision that a trusted source would give, and
//! publishes it through the same function as every run.

use std::collections::BTreeMap;

use archkeel_contract::DecidedBy;
use archkeel_eval::{Conformity, RulePremise, RunScope, WindowDecision};
use serde_json::{json, Map, Value};

use crate::assumed::{Premise, Premises};
use crate::rule_publication::RulePublication;
use crate::verification::{Run, Verification};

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
    publication.details.insert(
        "CYCLES".to_owned(),
        vec![
            ViolationDetail::of(&Violation::Cycle(Box::new(cycle)), |_| None),
            ViolationDetail::of(&Violation::Cycle(Box::new(empty_path_cycle)), |_| None),
        ],
    );
    let parts = Map::from_iter([("mode".into(), json!("verification"))]);
    let run = Run {
        status: Conformity::Fail,
        scope: &RunScope::Complete,
        publication: &publication,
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
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    assert_eq!(result["declared_rules_count"], 0);
    assert_eq!(result["builtin_checks_count"], 0);
    assert_eq!(result["evaluated_rules_count"], 1);
}

fn publish_finding(rule: &str, kind: &str, violation: &archkeel_eval::Violation) -> Value {
    use crate::violation_detail::ViolationDetail;

    let mut publication = RulePublication::default();
    publication
        .rules
        .insert(rule.to_owned(), (kind.to_owned(), Conformity::Fail));
    publication.details.insert(
        rule.to_owned(),
        vec![ViolationDetail::of(violation, |label| {
            Some(label.to_owned())
        })],
    );
    let parts = Map::from_iter([("mode".into(), json!("verification"))]);
    let run = Run {
        status: Conformity::Fail,
        scope: &RunScope::Complete,
        publication: &publication,
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    result["findings"][0].clone()
}

fn sample_cited(src: &str, dst: &str) -> archkeel_eval::Cited {
    archkeel_eval::Cited {
        possible: false,
        import: Some("IMP-1".to_owned()),
        source_module: src.to_owned(),
        target_module: dst.to_owned(),
        source_component: None,
        target_component: None,
        evidence: vec!["EVD-1".to_owned()],
    }
}

#[test]
fn finding_publishes_sigs_and_requires_binding_and_declaration() {
    use archkeel_eval::{MismatchedSignature, Violation};

    let sig = publish_finding(
        "SIGS",
        "signature_conformity",
        &Violation::SignatureMismatch(Box::new(MismatchedSignature {
            id: "VIO-SIG".to_owned(),
            rule: "SIGS".to_owned(),
            component: "billing".to_owned(),
            operation: "api.charge".to_owned(),
            binding: Some("billing.api:charge".to_owned()),
            place: "parameter amount".to_owned(),
            declared: "integer".to_owned(),
            observed: "str".to_owned(),
            evidence: vec!["EVD-1".to_owned()],
        })),
    );
    assert_eq!(sig["source_component"], "billing");
    assert_eq!(sig["target_component"], "billing");
    assert_eq!(sig["observed_binding"], "billing.api:charge");
    assert_eq!(
        sig["contract_declaration"],
        "component:billing#provides.api.charge"
    );
    let granted = publish_finding(
        "REQUIRES",
        "complete_requires",
        &Violation::Unrequired {
            id: "VIO-REQ-GRANT".to_owned(),
            rule: "REQUIRES".to_owned(),
            cited: sample_cited("checkout.app", "billing.api"),
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            has_grant: true,
            symbol: Some("refund".to_owned()),
        },
    );
    assert_eq!(granted["observed_binding"], "billing.api:refund");
    assert_eq!(granted["fact_ids"], json!(["IMP-1"]));
    assert_eq!(
        granted["contract_declaration"],
        "component:checkout#requires.billing"
    );
    let ungranted = publish_finding(
        "REQUIRES-NONE",
        "complete_requires",
        &Violation::Unrequired {
            id: "VIO-REQ-NONE".to_owned(),
            rule: "REQUIRES-NONE".to_owned(),
            cited: sample_cited("checkout.app", "billing.api"),
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            has_grant: false,
            symbol: None,
        },
    );
    assert_eq!(ungranted["observed_binding"], "billing.api");
    assert_eq!(ungranted["contract_declaration"], Value::Null);
}

#[test]
fn finding_publishes_boundary_and_file_size_binding_and_declaration() {
    use archkeel_eval::{OversizedFile, Published, Violation};

    let cases = [
        (
            "BOUNDARY",
            "interface_boundary",
            Violation::PrivateImport {
                id: "VIO-PRIV".to_owned(),
                rule: "BOUNDARY".to_owned(),
                cited: sample_cited("rs_app.consumer", "rs_app.provider.internal"),
                symbol: Some("InternalRow".to_owned()),
                source_component: "consumer".to_owned(),
                target_component: "provider".to_owned(),
                target_has_public: true,
            },
            json!("rs_app.provider.internal:InternalRow"),
            json!("component:provider#provides"),
        ),
        (
            "BOUNDARY-PUB",
            "interface_boundary",
            Violation::Publication(Box::new(Published {
                id: "VIO-PUB".to_owned(),
                rule: "BOUNDARY-PUB".to_owned(),
                cited: sample_cited("rs_app.provider", "rs_app.provider"),
                name: "secret_op".to_owned(),
                component: "provider".to_owned(),
            })),
            json!("rs_app.provider:secret_op"),
            json!("component:provider#provides"),
        ),
        (
            "FILE-SIZE",
            "file_size",
            Violation::FileSize(Box::new(OversizedFile {
                id: "VIO-FS".to_owned(),
                rule: "FILE-SIZE".to_owned(),
                path: "src/big.rs".to_owned(),
                lines: 600,
            })),
            Value::Null,
            json!("rule:FILE-SIZE"),
        ),
    ];
    for (rule, kind, violation, binding, decl) in cases {
        let row = publish_finding(rule, kind, &violation);
        assert_eq!(row["observed_binding"], binding, "{rule}");
        assert_eq!(row["contract_declaration"], decl, "{rule}");
    }
}
#[test]
fn a_failing_member_without_a_site_keeps_fail_and_has_no_fact_id() {
    use archkeel_eval::Violation;

    let mut cited = sample_cited("checkout.app", "billing.api");
    cited.import = None;
    let finding = publish_finding(
        "REQUIRES",
        "complete_requires",
        &Violation::Unrequired {
            id: "VIO-SYNTHETIC".to_owned(),
            rule: "REQUIRES".to_owned(),
            cited,
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            has_grant: true,
            symbol: Some("uses:Item.secret".to_owned()),
        },
    );
    assert_eq!(finding["status"], "FAIL");
    assert_eq!(finding["fact_ids"], json!([]));
}
