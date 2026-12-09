// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The receipt and the rule check of `Scope::complete` (slice S4, AD-378): a proof is only for a
//! rule of the contract of the model, of a kind whose receipt the model knows.

use crate::{Decision, Verdict};
use archkeel_model::{Part, Reason, Unsupported};
use serde_json::json;

use crate::tests::{contract, decision, reply, set_component, set_rule, shop_settings};

fn unchanged<T>(_: &mut T) {}

fn unread(part: Part) -> Reason {
    Reason::Unsupported(Unsupported::ScopeProof(part))
}

#[test]
fn a_partial_file_listing_keeps_every_unread_file_and_a_measured_violation() {
    use archkeel_facts::data::file_sizes::FileSizes;
    use std::collections::BTreeMap;

    let contract = contract(|contract| {
        contract[0].1["rules"] = json!([{
            "id": "SIZE", "kind": "file_size", "source": {"include": ["src/**"]},
            "max_lines": 1, "rationale": "Limit the source file size.",
            "provenance": ["docs/a.md"], "decided_by": "architect",
        }]);
    })
    .unwrap();
    let reply = reply(unchanged).unwrap();
    let unreadable: Vec<_> = (0..24)
        .map(|id| format!("src/unreadable-{id:02}.ts"))
        .collect();
    let settings = shop_settings().with_file_sizes(BTreeMap::from([(
        "SIZE".to_owned(),
        FileSizes {
            max_lines: 1,
            lines: BTreeMap::from([("src/oversize.ts".to_owned(), 2)]),
            listing_error: Some("Git could not list every source file".to_owned()),
            unreadable: unreadable.clone(),
        },
    )]));
    let model = crate::tests::derive_model(&contract, &reply, settings).unwrap();
    let outcomes = crate::evaluate(&model, None);
    let result = outcomes[0].result();
    assert_eq!(result.conformity(), crate::Conformity::Fail);
    assert_eq!(outcomes[0].violations().len(), 1);
    assert_eq!(result.holds().len(), 25);
    assert_eq!(
        result.holds()[0],
        Reason::MissingSource("Git could not list every source file".to_owned())
    );
    for path in unreadable {
        assert!(result
            .holds()
            .contains(&Reason::MissingSource(format!("read {path} as UTF-8"))));
    }
}

#[test]
fn a_planned_module_passes_the_subject_check_but_gives_no_receipt() {
    // The planned module matches the source, so the observation stays complete; no module of
    // the reply lies below the source, so the rule has no receipt (`NoSubjects`).
    let outcomes = crate::tests::run(
        |c| {
            set_component(c, "COMP-DATA", "planned", json!(["shop.absent.later"]));
            set_rule(c, "ASSIGNMENT", "source", json!("shop.absent"));
        },
        unchanged,
    );
    let expected = Decision::unknown(Reason::NoSubjects);
    assert_eq!(decision(&outcomes, "ASSIGNMENT"), Some(expected));
    assert!(decision(&outcomes, "LAYOUT").is_some_and(|d| matches!(d.verdict(), Verdict::Pass(_))));
}

#[test]
fn a_rule_of_another_contract_gets_no_proof() {
    let (Some(own), Some(other), Some(reply)) = (
        contract(unchanged),
        contract(|c| c[0].1["rules"][1]["source"] = json!("shop.src")),
        reply(unchanged),
    ) else {
        return assert_eq!("the inputs load", "");
    };
    let Ok(model) = crate::tests::derive_model(&own, &reply, shop_settings()) else {
        return assert_eq!("the model derives", "");
    };
    let rule = &other.rules()[1];
    let reason = crate::scope_order::rule_causes(&model, rule, false)
        .into_iter()
        .next();
    assert_eq!(reason, Some(unread(Part::ForeignRule)));
    let own_rule = &own.rules()[1];
    assert!(crate::scope_order::rule_causes(&model, own_rule, false).is_empty());
}

#[test]
fn a_kind_whose_receipt_the_model_does_not_know_gets_no_proof() {
    let (Some(own), Some(reply)) = (contract(unchanged), reply(unchanged)) else {
        return assert_eq!("the inputs load", "");
    };
    let Ok(model) = crate::tests::derive_model(&own, &reply, crate::tests::unrooted_settings())
    else {
        return assert_eq!("the model derives", "");
    };
    for rule in own.rules() {
        let kind = archkeel_contract::kind_of(rule);
        let reason = crate::scope_order::rule_causes(&model, rule, false)
            .into_iter()
            .next();
        use archkeel_contract::RuleKind as K;
        let expected = match kind {
            // Every kind that ranges over the model reads the scan roots: `needs_scan_coverage` (AD-380, AD-384,
            // and the coverage of every kind). The receipt of the kind itself would come first.
            K::CompleteAssignment
            | K::RootLayout
            | K::ExternalDependencyScope
            | K::CompleteExternalScope
            | K::ForbiddenDependency
            | K::SiblingIsolation
            | K::CompleteRequires
            | K::NoComponentCycles => Some(Reason::Unsupported(Unsupported::ScopeProof(
                archkeel_model::Part::ScanRoots,
            ))),
            other => Some(Reason::Unsupported(Unsupported::Rule(other))),
        };
        assert_eq!(reason, expected);
    }
}

#[test]
fn a_layout_root_that_only_a_planned_module_matches_gives_no_receipt() {
    // The planned module passes the subject check; no module of the reply lies below the root,
    // so the rule has no receipt (review of #1066, finding 4).
    let outcomes = crate::tests::run(
        |c| {
            set_component(c, "COMP-DATA", "planned", json!(["shop.later.thing"]));
            set_rule(c, "LAYOUT", "root", json!("shop.later"));
            set_rule(c, "LAYOUT", "allowed_children", json!([]));
        },
        unchanged,
    );
    let expected = Decision::unknown(Reason::NoSubjects);
    assert_eq!(decision(&outcomes, "LAYOUT"), Some(expected));
}

#[test]
fn a_pass_names_its_rule_and_its_model() {
    // Review of #1066, finding 6: a value can move, so the identity of a PASS is checked.
    let (Some(own), Some(first), Some(second)) =
        (contract(unchanged), reply(unchanged), reply(unchanged))
    else {
        return assert_eq!("the inputs load", "");
    };
    let (Ok(a), Ok(b)) = (
        crate::tests::derive_model(&own, &first, shop_settings()),
        crate::tests::derive_model(&own, &second, shop_settings()),
    ) else {
        return assert_eq!("the models derive", "");
    };
    let outcomes = crate::evaluate(&a, None);
    let pass = decision(&outcomes, "ASSIGNMENT").expect("assignment decision");
    assert!(pass.passes(&a, "ASSIGNMENT"));
    assert_eq!(pass.reason(), None);
    assert!(!pass.passes(&b, "ASSIGNMENT"));
    assert!(!pass.passes(&a, "LAYOUT"));
    assert!(!Decision::fail().passes(&a, "ASSIGNMENT"));
    assert!(!pass.clone().passes(&b, "ASSIGNMENT"));
}
