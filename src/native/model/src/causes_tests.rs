// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The words of a cause that holds a rule through module pairs: a pair is counted as a pair, and
//! a cut list says how many pairs it shows.

use super::{Cause, Held};
use crate::causes_interface::{HeldImport, InterfaceGap, InterfaceHold};
use crate::coverage::PairOrigin;

fn pairs(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|n| (format!("s{n}"), format!("t{n}")))
        .collect()
}

fn text(count: usize) -> String {
    let all = pairs(count);
    let held = Held::of(all.iter().map(|(s, t)| (s.as_str(), t.as_str()))).expect("a pair");
    Cause::PairGaps(held).to_string()
}

#[test]
fn a_cut_list_names_its_unit_and_how_many_pairs_it_shows() {
    assert_eq!(
        text(8),
        "8 module pairs with gaps that the contract does not allow (showing 5): \
         s0 -> t0, s1 -> t1, s2 -> t2, s3 -> t3, s4 -> t4 and 3 more pairs"
    );
}

#[test]
fn a_complete_list_has_no_showing_note() {
    assert_eq!(
        text(2),
        "2 module pairs with gaps that the contract does not allow: s0 -> t0, s1 -> t1"
    );
    assert_eq!(
        text(1),
        "1 module pair with gaps that the contract does not allow: s0 -> t0"
    );
    assert!(!text(5).contains("showing"));
}

#[test]
fn no_pair_gives_no_cause() {
    assert!(Held::of(std::iter::empty()).is_none());
}

#[test]
fn a_dropped_gap_cause_uses_the_same_unit() {
    let all = pairs(1);
    let held = Held::of(all.iter().map(|(s, t)| (s.as_str(), t.as_str()))).expect("a pair");
    assert_eq!(
        Cause::AllowedPairGaps(held).to_string(),
        "1 module pair with gaps that the contract allows and that can change the rule: s0 -> t0"
    );
}

#[test]
fn two_records_of_one_pair_are_one_pair_and_two_records() {
    let held = Held::of([("a", "b"), ("a", "b")].into_iter()).expect("a pair");
    assert_eq!((held.count(), held.pairs().len()), (1, 2));
    assert_eq!(
        Cause::PairGaps(held).to_string(),
        "1 module pair with gaps that the contract does not allow (from 2 gap records): a -> b"
    );
}

#[test]
fn a_cut_list_shows_distinct_pairs_and_counts_them_not_the_records() {
    let records: Vec<(String, String)> = (0..7)
        .flat_map(|n| std::iter::repeat_n((format!("s{n}"), format!("t{n}")), 2))
        .collect();
    let held = Held::of(records.iter().map(|(s, t)| (s.as_str(), t.as_str()))).expect("a pair");
    assert_eq!(
        (held.count(), held.pairs().len(), held.shown().len()),
        (7, 14, 5)
    );
    assert!(Cause::PairGaps(held).to_string().starts_with(
        "7 module pairs with gaps that the contract does not allow (from 14 gap records) \
         (showing 5): s0 -> t0, s1 -> t1, s2 -> t2, s3 -> t3, s4 -> t4 and 2 more pairs"
    ));
}

#[test]
fn an_interface_hold_lists_its_imports_and_cuts_the_list() {
    let names: Vec<String> = (0..7).map(|n| format!("m{n}")).collect();
    let listed = names.iter().map(|n| HeldImport {
        gap: InterfaceGap::PublicationRoute,
        source: "a".to_owned(),
        target: n.clone(),
        name: Some("X".to_owned()),
        cause: None,
        written_cause: None,
        site_id: None,
        evidence: Vec::new(),
    });
    let hold = InterfaceHold::of(listed).expect("an import");
    assert_eq!(
        hold.to_string(),
        "interface_boundary: unproven publication route: 7 imports (showing 5): \
         a -> m0:X (unproven publication route), a -> m1:X (unproven publication route), \
         a -> m2:X (unproven publication route), a -> m3:X (unproven publication route), \
         a -> m4:X (unproven publication route) and 2 more"
    );
    assert!(InterfaceHold::of(std::iter::empty()).is_none());
}

#[test]
fn an_interface_hold_counts_each_class_and_names_the_cause_in_its_text() {
    use archkeel_facts::vocab::RouteWithheld;
    let held = |target: &str, cause: Option<(RouteWithheld, Option<String>)>| HeldImport {
        gap: InterfaceGap::PublicationRoute,
        source: "a".to_owned(),
        target: target.to_owned(),
        name: Some("X".to_owned()),
        cause,
        written_cause: None,
        site_id: None,
        evidence: vec!["EVD-1".to_owned()],
    };
    let hold = InterfaceHold::of(
        [
            held("m1", Some((RouteWithheld::AmbiguousReexport, None))),
            held("m2", Some((RouteWithheld::AmbiguousReexport, None))),
            held(
                "m3",
                Some((RouteWithheld::OutsideWrite, Some("m3".to_owned()))),
            ),
            held("m4", None),
        ]
        .into_iter(),
    )
    .expect("an import");
    let classes: Vec<_> = hold.classes().collect();
    assert_eq!(
        classes,
        [
            (InterfaceGap::PublicationRoute, None, 1),
            (
                InterfaceGap::PublicationRoute,
                Some(RouteWithheld::AmbiguousReexport),
                2
            ),
            (
                InterfaceGap::PublicationRoute,
                Some(RouteWithheld::OutsideWrite),
                1
            ),
        ]
    );
    let text = hold.to_string();
    assert!(text.contains("a -> m1:X (unproven publication route, ambiguous_reexport)"));
    assert!(text.contains("outside_write m3"));
    assert_eq!(hold.total(), 4);
}

#[test]
fn a_pair_gap_names_its_origin_from_its_flags() {
    use crate::pair_gaps::origin;
    assert_eq!(origin(false, true, true), PairOrigin::UnobservedModule);
    assert_eq!(origin(true, false, true), PairOrigin::Dispatch);
    assert_eq!(origin(true, false, false), PairOrigin::NotExecutionOnly);
    assert_eq!(origin(true, true, false), PairOrigin::UnownedEnd);
}

#[test]
fn an_interface_hold_keeps_every_import_for_the_frame_and_shows_five() {
    let held = (0..30).map(|n| HeldImport {
        gap: InterfaceGap::PublicationRoute,
        source: "a".to_owned(),
        target: format!("m{n}"),
        name: None,
        cause: None,
        written_cause: None,
        site_id: None,
        evidence: Vec::new(),
    });
    let hold = InterfaceHold::of(held).expect("an import");
    assert_eq!((hold.total(), hold.imports().len()), (30, 30));
    assert!(hold.to_string().contains("(showing 5)"));
    assert!(hold.to_string().ends_with("and 25 more"));
}
