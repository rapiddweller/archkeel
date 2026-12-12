// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match declarations to the scope, line and statement of a window site.

use archkeel_model::TrojanHorseProblem;
use serde_json::{json, Value};

use super::{
    assert_held_by_trojan_horse, declared, run, run_in, run_with, trojan_horse_gap, trojan_horses,
    word, STATEMENT,
};
use crate::gap_scope_tests::INDEX;

/// Two `eval` sites of `Calc.run` at the lines 7 and 9, or `lines`.
fn calc_sites(lines: &'static [u32]) -> impl FnOnce(&mut Value) {
    move |reply: &mut Value| {
        let gaps = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let site = json!({"form": "eval", "line": line, "scope": "Calc.run"});
                trojan_horse_gap(&format!("UNKNOWN-00000000000000e{index}"), site)
            })
            .collect();
        trojan_horses(reply, gaps);
    }
}

#[test]
fn an_edit_above_the_site_moves_the_line_and_a_declaration_with_a_scope_still_applies() {
    // AD-1480: the site is at line 7 of the module level; the hint says 99, as after an edit.
    let found = run(vec![declared(
        "D-EVAL",
        json!({"scope": "", "line": 99}),
        &[],
    )]);
    assert_eq!(found.applied, ["D-EVAL"], "{:?}", found.problems);
    assert!(found.problems.is_empty());
    assert_eq!(word(&found, "DOMAIN-NO-DATA"), "UNKNOWN");
    // Without a scope the line must still be exact: the old declaration does not apply.
    let strict = run(vec![declared("D-EVAL", json!({"line": 99}), &[])]);
    assert!(strict.applied.is_empty());
    assert_held_by_trojan_horse(&strict);
}

#[test]
fn a_site_that_moved_to_another_function_is_a_named_gap_that_lists_the_sites() {
    let found = run_with(
        vec![declared(
            "D-EVAL",
            json!({"scope": "Calc.other", "line": 7}),
            &[],
        )],
        calc_sites(&[7]),
    );
    assert!(found.applied.is_empty());
    assert_eq!(
        found.problems,
        [(
            "D-EVAL".to_owned(),
            TrojanHorseProblem::Unmatched(
                "line 7 scope Calc.run statement aaaaaaaaaaaaaaaa".to_owned()
            )
        )]
    );
    assert!(found.run.is_err(), "the site holds the run");
}

#[test]
fn an_ambiguous_legacy_scope_needs_an_exact_line() {
    // Without a line hint, an ambiguous legacy scope reports Ambiguous(2).
    let no_line = declared("D-EVAL", json!({"scope": "Calc.run"}), &[]);
    let found = run_with(vec![no_line], calc_sites(&[7, 9]));
    assert!(found.applied.is_empty());
    assert_eq!(
        found.problems,
        [("D-EVAL".to_owned(), TrojanHorseProblem::Ambiguous(2))]
    );
    // A line hint that matches zero sites in the scope is Unmatched rather than Ambiguous.
    let stale_hint = declared("D-EVAL", json!({"scope": "Calc.run", "line": 50}), &[]);
    let found = run_with(vec![stale_hint], calc_sites(&[7, 9]));
    assert!(found.applied.is_empty());
    assert!(matches!(
        found.problems.as_slice(),
        [(id, TrojanHorseProblem::Unmatched(_))] if id == "D-EVAL"
    ));
    // The line picks one of them.
    let by_line = declared("D-EVAL", json!({"scope": "Calc.run", "line": 9}), &[]);
    assert_eq!(
        run_with(vec![by_line], calc_sites(&[7, 9])).applied,
        ["D-EVAL"]
    );
}

#[test]
fn a_legacy_count_cannot_supply_a_declared_edge_or_narrow_a_gap() {
    for (count, lines) in [(1, &[7][..]), (2, &[7, 9][..]), (2, &[8, 10][..])] {
        let counted = declared(
            "D-EVAL",
            json!({"scope": "Calc.run", "line": 7, "count": count}),
            &["shop.src.data"],
        );
        let observed = run_with(Vec::new(), calc_sites(lines));
        let found = run_with(vec![counted], calc_sites(lines));
        assert!(found.applied.is_empty());
        assert_eq!(found.rules, observed.rules);
        assert!(found.attributed.is_empty());
        assert_eq!(
            found.problems,
            [("D-EVAL".to_owned(), TrojanHorseProblem::LegacyCount)]
        );
    }
}

#[test]
fn a_refused_count_does_not_conflict_with_one_legacy_site() {
    let counted = declared(
        "D-COUNT",
        json!({"scope": "Calc.run", "line": 7, "count": 2}),
        &["shop.src.data"],
    );
    let single = declared("D-SITE", json!({"scope": "Calc.run", "line": 7}), &[]);
    let found = run_with(vec![counted, single], calc_sites(&[7, 9]));
    assert_eq!(found.applied, ["D-SITE"]);
    assert!(found.attributed.is_empty());
    assert_eq!(
        found.problems,
        [("D-COUNT".to_owned(), TrojanHorseProblem::LegacyCount)]
    );
}

/// One `eval` site of `Calc.run` at line 7 that states the statement hash `hash`.
fn stated_site(hash: &'static str) -> impl FnOnce(&mut Value) {
    move |reply: &mut Value| {
        let site = json!({"form": "eval", "line": 7, "scope": "Calc.run", "statement": hash});
        trojan_horses(
            reply,
            vec![trojan_horse_gap("UNKNOWN-00000000000000f0", site)],
        );
    }
}

#[test]
fn a_statement_hash_ties_the_declaration_to_the_code_of_the_site() {
    const SAME: &str = "0123456789abcdef";
    let stated = |hash: &str| {
        declared(
            "D-EVAL",
            json!({"scope": "Calc.run", "line": 90, "statement": hash}),
            &[],
        )
    };
    // The hash is the same and the line moved: the declaration applies.
    let found = run_with(vec![stated(SAME)], stated_site(SAME));
    assert_eq!(found.applied, ["D-EVAL"], "{:?}", found.problems);
    // The code of the site changed (AD-1480): same name, same scope, other hash. Not applied.
    let found = run_with(vec![stated(SAME)], stated_site("fedcba9876543210"));
    assert!(found.applied.is_empty());
    assert!(matches!(
        found.problems.as_slice(),
        [(_, TrojanHorseProblem::Unmatched(near))] if near.contains("statement fedcba9876543210")
    ));
    // A collector that states no hash cannot confirm the code: not applied, and never a PASS.
    let found = run_with(vec![stated(SAME)], |reply: &mut Value| {
        let site = json!({"form": "eval", "line": 7, "scope": "Calc.run", "statement": null});
        trojan_horses(
            reply,
            vec![trojan_horse_gap("UNKNOWN-00000000000000f1", site)],
        );
    });
    assert!(found.applied.is_empty());
    assert!(matches!(
        found.problems.as_slice(),
        [(_, TrojanHorseProblem::Unmatched(_))]
    ));
    // A record with a line and no scope keeps the exact-line match, as before.
    let plain = declared("D-EVAL", json!({"line": 7}), &[]);
    assert_eq!(run_with(vec![plain], stated_site(SAME)).applied, ["D-EVAL"]);
}

#[test]
fn a_record_with_a_scope_and_no_statement_is_invalid_and_never_applies() {
    // AD-1480: a name in a scope does not show that the code is the code that was reviewed.
    let mut record = declared("D-EVAL", json!({"scope": ""}), &[]);
    record.as_object_mut().map(|item| item.remove("statement"));
    let found = run(vec![record]);
    assert!(found.applied.is_empty());
    assert_eq!(
        found.problems,
        [(
            "D-EVAL".to_owned(),
            TrojanHorseProblem::ScopeWithoutStatement
        )]
    );
    assert_eq!(
        found.problems[0].1.code().as_str(),
        "trojan_horse_reach.invalid"
    );
    assert!(found.problems[0].1.text().contains("Add the `statement`"));
    // A record with a line only keeps the exact-line match.
    let found = run(vec![declared("D-EVAL", json!({"line": 7}), &[])]);
    assert_eq!(found.applied, ["D-EVAL"], "{:?}", found.problems);
}

#[test]
fn a_record_with_a_line_and_a_statement_but_no_scope_keeps_the_exact_line() {
    // Review of AD-1480: the hash is an extra condition, never a reason to drop the line.
    let stated = |line: u64| {
        declared(
            "D-EVAL",
            json!({"line": line, "statement": "aaaaaaaaaaaaaaaa"}),
            &[],
        )
    };
    assert_eq!(run(vec![stated(7)]).applied, ["D-EVAL"]);
    let found = run(vec![stated(9)]);
    assert!(found.applied.is_empty());
    assert!(matches!(
        found.problems.as_slice(),
        [(_, TrojanHorseProblem::Unmatched(_))]
    ));
}

/// A `user_code` record of the `eval` of `Calc.run` (AD-1620), contract 3.23.0.
fn user_code(extra: Value) -> Value {
    let mut item = json!({"id": "U-1", "module": INDEX, "trojan_horse": "eval", "changes": [],
        "user_code": true, "rationale": "The text is user input.", "provenance": ["d.md"]});
    for (key, value) in extra.as_object().into_iter().flatten() {
        item[key] = value.clone();
    }
    item
}

fn user_premise() -> (&'static str, Value) {
    let premise = json!({"id": "P-USER", "name": "user_code_outside_product",
        "rationale": "The expression text is user input.", "provenance": ["d.md"]});
    ("3.23.0", json!([premise]))
}

#[test]
fn a_user_code_record_with_a_scope_and_no_statement_is_invalid_and_never_applies() {
    let record = user_code(json!({"scope": "Calc.run", "line": 7}));
    let found = run_in(user_premise(), vec![record], calc_sites(&[7]));
    assert!(found.applied.is_empty());
    assert_eq!(
        found.problems,
        [("U-1".to_owned(), TrojanHorseProblem::ScopeWithoutStatement)]
    );
}

#[test]
fn a_user_code_record_with_a_statement_is_unmatched_when_the_eval_argument_changes() {
    let record = user_code(json!({"scope": "Calc.run", "line": 7, "statement": STATEMENT}));
    let same = run_in(user_premise(), vec![record.clone()], stated_site(STATEMENT));
    assert_eq!(same.applied, ["U-1"], "{:?}", same.problems);
    let changed = run_in(
        user_premise(),
        vec![record],
        stated_site("bbbbbbbbbbbbbbbb"),
    );
    assert!(changed.applied.is_empty());
    assert!(matches!(
        changed.problems.as_slice(),
        [(_, TrojanHorseProblem::Unmatched(_))]
    ));
}
