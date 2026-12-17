// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn an_open_window_keeps_independent_verdicts_and_holds() {
    let result = |conformity| {
        RuleResult::new(conformity).with_declared(vec![UsedPremise {
            kind: PremiseKind::TrojanHorseReach,
            subject: "site".to_owned(),
        }])
    };
    let passing = result(Conformity::Pass);
    assert_eq!(passing.conformity(), Conformity::Unknown);
    assert!(passing.premises().is_empty());
    assert_eq!(passing.holds().len(), 1);
    for (before, expected) in [
        (RuleResult::new(Conformity::Pass), Conformity::Pass),
        (passing, Conformity::Unknown),
        (result(Conformity::Fail), Conformity::Fail),
    ] {
        let ids = vec!["UNKNOWN-window".to_owned()];
        let holds = before.holds().len();
        let after = before.linked(&WindowApprovals::default(), ids.clone());
        assert_eq!(after.conformity(), expected);
        assert!(after.premises().is_empty());
        assert_eq!(after.windows(), ids);
        assert_eq!(after.holds().len(), holds);
    }
}

#[test]
fn an_approved_window_can_make_a_conditional_pass() {
    use archkeel_contract::DecidedBy;
    let approval = WindowDecision {
        premise_id: "P-approved".to_owned(),
        decided_by: DecidedBy::Architect,
        authored_by: DecidedBy::Agent,
        approved_by: "Reviewer".to_owned(),
        pattern_id: "APPROVAL".to_owned(),
    };
    let declared = || {
        vec![UsedPremise {
            kind: PremiseKind::Declared(
                archkeel_contract::PremiseName::StaticPagesServedFromTheirDirectory,
            ),
            subject: "written Rust inventory".to_owned(),
        }]
    };
    let approved = RuleResult::new(Conformity::Pass).approved([&approval]);
    assert_eq!(approved.conformity(), Conformity::ConditionalPass);
    assert_eq!(approved.premises().len(), 1);
    let unsupported = approved.with_declared(declared());
    assert_eq!(unsupported.conformity(), Conformity::Unknown);
    assert!(unsupported.premises().is_empty());
    assert_eq!(unsupported.holds().len(), 1);
    assert!(format!("{:?}", unsupported.holds()[0])
        .contains("static_pages_served_from_their_directory"));
    let failed = RuleResult::new(Conformity::Fail)
        .approved([&approval])
        .with_declared(declared());
    assert_eq!(failed.conformity(), Conformity::Fail);
    assert!(failed.premises().is_empty());
    assert_eq!(failed.holds().len(), 1);
    assert!(format!("{:?}", failed.holds()[0]).contains("static_pages_served_from_their_directory"));

    let existing = Cause::Receipt("a separate missing fact").into();
    let mut unknown = RuleResult::new(Conformity::Unknown);
    unknown.add_holds([existing]);
    let unknown = unknown.with_declared(declared());
    assert_eq!(unknown.conformity(), Conformity::Unknown);
    assert_eq!(unknown.holds().len(), 2);
    assert!(
        format!("{:?}", unknown.holds()[1]).contains("static_pages_served_from_their_directory")
    );
}

#[test]
fn a_static_page_premise_cannot_make_a_conditional_pass() {
    let static_page = RuleResult::new(Conformity::Pass).with_declared(vec![
        UsedPremise {
            kind: PremiseKind::Declared(
                archkeel_contract::PremiseName::StaticPagesServedFromTheirDirectory,
            ),
            subject: "P-pages".to_owned(),
        },
        UsedPremise {
            kind: PremiseKind::TrojanHorseReach,
            subject: "another gap".to_owned(),
        },
    ]);
    assert_eq!(static_page.conformity(), Conformity::Unknown);
    assert!(format!("{:?}", static_page.holds()[0])
        .contains("static_pages_served_from_their_directory"));
    assert_eq!(
        static_page.holds()[1],
        Cause::Receipt("trojan_horse_reach has no approved decision").into()
    );
}
