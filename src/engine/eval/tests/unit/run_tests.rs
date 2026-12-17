// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use Conformity::*;

#[test]
fn a_missing_model_does_not_hide_a_test_scope_hold() {
    let missing = Reason::MissingInput(archkeel_model::Input::Reply);
    let test = Reason::NotComplete(Cause::Runtime);
    let rows = crate::evaluate_verification(VerificationRequest {
        model: Err((&missing, None)),
        tree_hold: None,
        test_scope: Some(&test),
        uml: None,
        fixed: None,
        window_reviews: None,
    });
    assert!(rows.engineering().is_ok_and(|groups| groups.is_empty()));
    let (scope, holds, complete) = run_scope(Err(&missing), Some(&test), &rows);
    assert_eq!(scope, RunScope::Open(missing.clone()));
    assert_eq!(holds, [missing, test]);
    assert!(!complete);
}

#[test]
fn a_run_takes_the_strongest_finding() {
    assert_eq!(run_verdict([Fail], false, true), Fail);
    assert_eq!(run_verdict([ConditionalPass], false, false), Unknown);
    assert_eq!(run_verdict([Pass], true, true), Unknown);
    assert_eq!(
        run_verdict([Pass, ConditionalPass], true, false),
        ConditionalPass
    );
    assert_eq!(run_verdict([Pass], true, false), Pass);
    let held = Reason::NoSubjects;
    let mut fail = RuleResult::new(Fail);
    fail.add_holds([held.clone()]);
    assert_eq!(fail.conformity(), Fail);
    let mut unknown = RuleResult::new(Unknown);
    unknown.add_holds([archkeel_model::Cause::Runtime.into(), held]);
    assert_eq!(
        unknown.reason(),
        Some(&archkeel_model::Cause::Runtime.into())
    );
}
