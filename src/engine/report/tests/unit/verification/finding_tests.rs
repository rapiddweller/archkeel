// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

fn publish_finding(rule: &str, kind: &str, violation: &archkeel_eval::Violation) -> Value {
    use crate::violation_detail::ViolationDetail;

    use archkeel_contract::testing::{node, tree};

    let contract = tree(&[
        ("", node("shop")),
        ("src/checkout", node("checkout")),
        ("src/billing", node("billing")),
        ("src/consumer", node("consumer")),
        ("src/provider", node("provider")),
    ])
    .unwrap();
    let model = crate::run_tests::model(contract.comparison(), true);
    let mut publication = RulePublication::default();
    publication
        .rules
        .insert(rule.to_owned(), (kind.to_owned(), Conformity::Fail));
    publication.details.insert(
        rule.to_owned(),
        vec![ViolationDetail::of(violation, Some(&model))],
    );
    let parts = Map::from_iter([("mode".into(), json!("verification"))]);
    let run = Run {
        status: Conformity::Fail,
        scope: &RunScope::Complete,
        publication: &publication,
        causes: &NO_REASONS,
        written: &NO_REASONS,
        assumption: None,
        excluded_sources: &[],
    };
    let result = serde_json::to_value(Verification::of(&run, &parts).unwrap()).unwrap();
    result["findings"][0].clone()
}

fn sample_cited(src: &str, dst: &str) -> archkeel_eval::Cited {
    archkeel_eval::cited_testing::cited(Some("IMP-1"), (src, dst), (None, None), &["EVD-1"])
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
            declaration: "provides.api.charge".to_owned(),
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
}

#[test]
fn finding_publishes_requires_binding_cause_and_declaration() {
    use archkeel_eval::Violation;

    let granted = publish_finding(
        "REQUIRES",
        "complete_requires",
        &Violation::Unrequired {
            id: "VIO-REQ-GRANT".to_owned(),
            rule: "REQUIRES".to_owned(),
            cited: sample_cited("checkout.app", "billing.api"),
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            cause: archkeel_eval::RequiresCause::MissingPort,
            symbol: Some("refund".to_owned()),
        },
    );
    assert_eq!(granted["source_component"], "checkout");
    assert_eq!(granted["target_component"], "billing");
    assert_eq!(granted["observed_binding"], "billing.api:refund");
    assert_eq!(granted["cause"], "missing dependency port");
    assert_eq!(granted["requires_cause"], json!({"kind": "missing_port"}));
    assert_eq!(
        granted["guidance"],
        "Add a port of `billing` that covers this use to the grant `requires.billing` of the component `checkout`."
    );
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
            cause: archkeel_eval::RequiresCause::Undeclared,
            symbol: None,
        },
    );
    assert_eq!(ungranted["observed_binding"], "billing.api");
    assert_eq!(ungranted["requires_cause"], json!({"kind": "undeclared"}));
    assert_eq!(
        ungranted["guidance"],
        "Add a `requires` entry for `billing` to the component `checkout`, or remove the dependency."
    );
    assert_eq!(ungranted["contract_declaration"], Value::Null);
}

#[test]
fn finding_names_an_unused_required_grant() {
    let finding = publish_finding(
        "REQUIRES",
        "complete_requires",
        &archkeel_eval::Violation::Unrequired {
            id: "VIO-UNUSED".to_owned(),
            rule: "REQUIRES".to_owned(),
            cited: sample_cited("checkout.app", "billing.api"),
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            cause: archkeel_eval::RequiresCause::UnusedRequiredGrant,
            symbol: None,
        },
    );
    assert_eq!(
        finding["requires_cause"],
        json!({"kind": "unused_required_grant"})
    );
    assert_eq!(
        finding["cause"],
        "required dependency grant has no observed use"
    );
    assert_eq!(
        finding["guidance"],
        "The grant `requires.billing` of the component `checkout` is required, but no use was observed. Use it, or drop `obligation`."
    );
}

#[test]
fn finding_distinguishes_a_denied_member_from_a_missing_port() {
    let finding = publish_finding(
        "REQUIRES",
        "complete_requires",
        &archkeel_eval::Violation::Unrequired {
            id: "VIO-MEMBER".to_owned(),
            rule: "REQUIRES".to_owned(),
            cited: sample_cited("checkout.app", "billing.api"),
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            cause: archkeel_eval::RequiresCause::DeniedMember {
                type_name: "Invoice".to_owned(),
                member: "total".to_owned(),
            },
            symbol: Some("uses:Invoice.total".to_owned()),
        },
    );
    assert_eq!(finding["cause"], "dependency member access not granted");
    assert_eq!(
        finding["requires_cause"],
        json!({"kind": "denied_member", "type_name": "Invoice", "member": "total"})
    );
    assert_eq!(
        finding["guidance"],
        "Check whether `checkout` needs `Invoice.total`. Prefer an existing public operation. If the owner approves direct access, add `total` to `uses` for `Invoice` in `requires.billing`."
    );
    assert_eq!(
        finding["observed_binding"],
        "billing.api:uses:Invoice.total"
    );
}

#[test]
fn finding_publishes_boundary_and_limit_binding_and_declaration() {
    use archkeel_eval::{FileReading, Published, Violation};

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
            (json!("consumer"), json!("provider")),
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
            (json!("provider"), Value::Null),
            json!("rs_app.provider:secret_op"),
            json!("component:provider#provides"),
        ),
        (
            "FILE-SIZE",
            "limit",
            Violation::Limit(Box::new(FileReading {
                id: "VIO-FS".to_owned(),
                rule: "FILE-SIZE".to_owned(),
                path: "src/big.rs".to_owned(),
                metric: archkeel_contract::Metric::PhysicalLines,
                unit: archkeel_contract::Unit::File,
                value: 600,
                max: 500,
                limit_scope: "global".to_owned(),
                cause: "file exceeds its line limit",
                largest_files: Vec::new(),
            })),
            (Value::Null, Value::Null),
            Value::Null,
            json!("rule:FILE-SIZE"),
        ),
    ];
    for (rule, kind, violation, (source, target), binding, decl) in cases {
        let row = publish_finding(rule, kind, &violation);
        assert_eq!(row["source_component"], source, "{rule}");
        assert_eq!(row["target_component"], target, "{rule}");
        assert_eq!(row["observed_binding"], binding, "{rule}");
        assert_eq!(row["contract_declaration"], decl, "{rule}");
    }
}
#[test]
fn a_failing_member_without_a_site_keeps_fail_and_has_no_fact_id() {
    use archkeel_eval::Violation;

    let cited = archkeel_eval::cited_testing::cited(
        None,
        ("checkout.app", "billing.api"),
        (None, None),
        &["EVD-1"],
    );
    let finding = publish_finding(
        "REQUIRES",
        "complete_requires",
        &Violation::Unrequired {
            id: "VIO-SYNTHETIC".to_owned(),
            rule: "REQUIRES".to_owned(),
            cited,
            source_component: "checkout".to_owned(),
            target_component: "billing".to_owned(),
            cause: archkeel_eval::RequiresCause::MissingPort,
            symbol: Some("uses:Item.secret".to_owned()),
        },
    );
    assert_eq!(finding["status"], "FAIL");
    assert_eq!(finding["fact_ids"], json!([]));
}
