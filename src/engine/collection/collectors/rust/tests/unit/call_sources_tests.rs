// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};

use super::{select, Anchor, Endpoint, Gap};
use crate::type_reach_facts::{CompilerCall, Definition, Position};

const FILE: &str = "src/lib.rs";

fn at(line: i64, column: i64) -> Position {
    Position {
        file: FILE.to_owned(),
        line,
        column,
        end_line: line,
        end_column: column + 4,
    }
}

fn definition(line: i64, name: &str) -> Definition {
    Definition {
        at: at(line, 3),
        name: name.to_owned(),
    }
}

fn call(target: &Definition, site: Position) -> CompilerCall {
    CompilerCall {
        source: definition(1, "caller"),
        target: target.clone(),
        site,
        excerpt: "run()".to_owned(),
        macro_callsite: true,
    }
}

fn endpoint(name: &str, body_end: i64) -> Endpoint {
    Endpoint {
        id: FactId::new(format!("id:{name}")),
        module: ModuleName::new("app"),
        qualified: format!("app::{name}"),
        body_end,
        evidence: EvidenceId::new(format!("ev:{name}")),
    }
}

fn scanned(
    rows: &[(&Definition, Option<Endpoint>)],
) -> BTreeMap<Anchor<'static>, Option<Endpoint>> {
    rows.iter()
        .map(|(found, endpoint)| {
            let key: Anchor<'static> = (FILE, found.at.line, found.at.column, leak(&found.name));
            (key, endpoint.clone())
        })
        .collect()
}

fn leak(name: &str) -> &'static str {
    Box::leak(name.to_owned().into_boxed_str())
}

fn names(found: &super::Candidates) -> Vec<&str> {
    found.targets.iter().map(|t| t.qualified.as_str()).collect()
}

#[test]
fn one_compiler_target_binds_exactly() {
    let (caller, first) = (definition(1, "caller"), definition(20, "first"));
    let known = scanned(&[
        (&caller, Some(endpoint("caller", 10))),
        (&first, Some(endpoint("first", 22))),
    ]);
    let calls = BTreeSet::from([call(&first, at(2, 4))]);
    let found = select(&calls, &known);
    assert!(found.gaps.is_empty());
    assert_eq!(found.candidates.len(), 1);
    let only = &found.candidates[0];
    assert_eq!(only.exact().map(|t| t.id.as_str()), Some("id:first"));
}

#[test]
fn conflicting_compiler_targets_keep_every_candidate_without_a_binding() {
    let caller = definition(1, "caller");
    let (first, second) = (definition(20, "first"), definition(30, "second"));
    let known = scanned(&[
        (&caller, Some(endpoint("caller", 10))),
        (&first, Some(endpoint("first", 22))),
        (&second, Some(endpoint("second", 32))),
    ]);
    // The set order must not decide which candidate survives.
    let calls = BTreeSet::from([call(&second, at(2, 4)), call(&first, at(2, 4))]);
    let found = select(&calls, &known);
    assert!(found.gaps.is_empty());
    assert_eq!(found.candidates.len(), 1);
    let site = &found.candidates[0];
    assert!(site.exact().is_none());
    assert_eq!(names(site), ["app::first", "app::second"]);
    assert_eq!(site.unscanned, 0);
}

#[test]
fn a_target_outside_the_scan_keeps_the_scanned_candidate_partial() {
    let (caller, first) = (definition(1, "caller"), definition(20, "first"));
    let external = definition(90, "external");
    let known = scanned(&[
        (&caller, Some(endpoint("caller", 10))),
        (&first, Some(endpoint("first", 22))),
    ]);
    let calls = BTreeSet::from([call(&first, at(2, 4)), call(&external, at(2, 4))]);
    let found = select(&calls, &known);
    let site = &found.candidates[0];
    assert!(site.exact().is_none());
    assert_eq!((names(site), site.unscanned), (vec!["app::first"], 1));
}

#[test]
fn only_unscanned_or_ambiguous_targets_leave_an_unscanned_target_gap() {
    let caller = definition(1, "caller");
    let (twice, external) = (definition(20, "twice"), definition(90, "external"));
    let known = scanned(&[(&caller, Some(endpoint("caller", 10))), (&twice, None)]);
    let calls = BTreeSet::from([call(&twice, at(2, 4)), call(&external, at(3, 4))]);
    let found = select(&calls, &known);
    assert!(found.candidates.is_empty());
    let gaps: Vec<_> = found.gaps.into_iter().collect();
    assert_eq!(
        gaps,
        [
            ((FILE.to_owned(), 2, 4), Gap::UnscannedTarget),
            ((FILE.to_owned(), 3, 4), Gap::UnscannedTarget),
        ]
    );
}

#[test]
fn a_span_outside_its_caller_or_an_unknown_caller_is_unlinkable() {
    let (caller, first) = (definition(5, "caller"), definition(20, "first"));
    let known = scanned(&[
        (&caller, Some(endpoint("caller", 10))),
        (&first, Some(endpoint("first", 22))),
    ]);
    let mut before = call(&first, at(4, 4));
    before.source = caller.clone();
    let mut after = call(&first, at(11, 4));
    after.source = caller.clone();
    let unknown = call(&first, at(6, 4));
    let calls = BTreeSet::from([before, after, unknown]);
    let found = select(&calls, &known);
    assert!(found.candidates.is_empty());
    assert!(found.gaps.values().all(|gap| *gap == Gap::UnlinkableSpan));
    assert_eq!(found.gaps.len(), 3);
}

#[test]
fn every_gap_has_its_own_reason() {
    let reasons: BTreeSet<_> = [Gap::NoEvidence, Gap::UnlinkableSpan, Gap::UnscannedTarget]
        .map(Gap::reason)
        .into();
    assert_eq!(reasons.len(), 3);
}

#[test]
fn caller_only_body_cannot_support_either_end_of_a_compiler_witness() {
    let caller = definition(1, "caller");
    let body = definition(20, "body");
    let definitions = scanned(&[(&caller, Some(endpoint("caller", 10)))]);
    let mut from_body = call(&caller, at(21, 4));
    from_body.source = body.clone();
    let calls = BTreeSet::from([call(&body, at(2, 4)), from_body]);
    let found = select(&calls, &definitions);
    assert!(found.candidates.is_empty());
    assert_eq!(
        found.gaps.get(&(FILE.to_owned(), 2, 4)),
        Some(&Gap::UnscannedTarget)
    );
    assert_eq!(
        found.gaps.get(&(FILE.to_owned(), 21, 4)),
        Some(&Gap::UnlinkableSpan)
    );
}
