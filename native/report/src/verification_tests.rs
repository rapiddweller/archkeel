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
    let result = Verification::of(&run, &Map::from_iter(parts));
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
