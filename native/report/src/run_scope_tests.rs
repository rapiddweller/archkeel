// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_model::{Input, Reason};
use serde_json::{json, Value};

use super::RunScope;
use crate::ruling::{rule, Named};
use crate::run_tests::{contract, model_of, reply_with};

#[test]
fn the_scope_of_a_run_writes_the_word_complete_or_the_text_of_its_reason() {
    assert_eq!(
        serde_json::to_string(&RunScope::Complete).unwrap(),
        "\"complete\""
    );
    let reason = Reason::MissingInput(Input::Reply);
    let open = RunScope::Open(reason.clone());
    assert_eq!(
        serde_json::to_string(&open).unwrap(),
        serde_json::to_string(&reason.to_string()).unwrap()
    );
    assert_eq!(open.word(), reason.to_string());
    assert_ne!(open, RunScope::Complete);
}

/// AD-564: a gap holds only the rules that read its effect. The scope link names that same gap.
#[test]
fn a_gap_with_an_effect_is_named_for_each_rule_that_it_holds_and_for_no_other_rule() {
    const ID: &str = "UNKNOWN-00000000000000ee";
    const INDEX: &str = "shop.src.domain.index_x2e_ts";
    let reply = reply_with(|reply| {
        let gap = json!({
            "id": ID, "evidence_class": "UNKNOWN", "area": "source",
            "kind": "source_resolution_gap", "title": "site", "subjects": [INDEX],
            "evidence_ids": [], "fact_ids": [], "rule_ids": [], "provenance": [],
            "data": {"reason": "site", "module": INDEX, "resolution_dimension": "imports",
                     "effect": {"edges": {"sources": [INDEX]}}}
        });
        reply["facts"]["sections"][1]["records"] = json!([gap.clone()]);
        reply["facts"]["coverage"]["gaps"] = json!([gap]);
        reply["facts"]["coverage"]["full_scope"] = json!(false);
    });
    let rules = ["ASSIGNMENT", "LAYOUT", "DOMAIN-NO-DATA", "DATA-PEERS"];
    let model = model_of(&contract(&rules), &reply, true);
    let named = Named {
        fixed_runtime_load: Some(FixedRuntimeLoadRule::Standalone),
        ..Named::default()
    };
    let ruling = rule(Ok(&model), named).unwrap();
    let value = serde_json::to_value(&ruling).unwrap();
    assert_eq!(value["status"], "UNKNOWN");
    for passed in ["ASSIGNMENT", "LAYOUT", "DATA-PEERS"] {
        assert_eq!(value["rules"][passed][1], "PASS", "{passed}");
    }
    let beyond = "no one of the 1 gaps with a stated effect can change the rule";
    let passed = json!({"ASSIGNMENT": beyond, "LAYOUT": beyond, "DATA-PEERS": beyond});
    assert_eq!(value["beyond"], passed);
    assert_eq!(value["rules"]["DOMAIN-NO-DATA"][1], "UNKNOWN");
    assert_eq!(value["unknown_kinds"]["DOMAIN-NO-DATA"], "scope_incomplete");
    let gaps = model.root().graph().coverage_gaps();
    assert_eq!(
        gaps.iter().map(|gap| gap.whole).collect::<Vec<_>>(),
        [false]
    );
    let explain = serde_json::to_value(ruling.explain(gaps, &[])).unwrap_or(Value::Null);
    let holds = &explain["holds"];
    let held = &holds["rules"]["DOMAIN-NO-DATA"];
    assert_eq!(held["kind"], "scoped_gaps");
    assert_eq!((&held["gaps"], &held["total"]), (&json!([ID]), &json!(1)));
    assert_eq!(holds["gaps"][0]["id"], ID);
    assert_eq!(holds["gaps"][0]["rules"], json!(["DOMAIN-NO-DATA"]));
    assert_eq!(
        value["scope_holds"]["WINDOWS-ACCEPTED"],
        json!({"complete": true, "count": 1, "holds": [{"kind": "scoped_gaps", "id": ID, "cause": "site",
            "link": {"kind": "door", "rule": "DOMAIN-NO-DATA"}}]})
    );
}
