// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{edge, Site};
use crate::symbol_values::construction;
use crate::symbols::{Entity, Symbols};
use archkeel_contract::{EntityKind, RelationshipKind, ResolutionKind};
use archkeel_facts::data::CallData;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::nested::Construction;
use archkeel_facts::vocab::Status;

#[test]
fn a_decided_call_without_targets_is_not_applicable() {
    let mut table = Symbols::default();
    edge(
        &mut table,
        Site {
            reason: None,
            fact_id: None,
            kind: RelationshipKind::Calls,
            source: "run".to_owned(),
            names: &[],
            status: Status::Decided,
            count: Some(0),
            truncated: Some(false),
            evidence: vec!["site".to_owned()],
        },
    );

    assert_eq!(table.edges[0].resolution, ResolutionKind::NotApplicable);
    assert!(table.edges[0].target.is_none());
    assert!(table.broken.is_none());
}

#[test]
fn a_decided_call_cannot_carry_targets() {
    let mut table = Symbols::default();
    let names = ["helper".to_owned()];
    edge(
        &mut table,
        Site {
            reason: None,
            fact_id: None,
            kind: RelationshipKind::Calls,
            source: "run".to_owned(),
            names: &names,
            status: Status::Decided,
            count: Some(1),
            truncated: Some(false),
            evidence: vec!["site".to_owned()],
        },
    );

    assert_eq!(
        table.broken.as_deref(),
        Some("a decided call does not prove an empty target set")
    );
    assert!(table.edges.is_empty());
}

#[test]
fn a_decided_call_with_truncated_candidates_is_not_applicable() {
    let mut table = Symbols::default();
    edge(
        &mut table,
        Site {
            reason: None,
            fact_id: None,
            kind: RelationshipKind::Calls,
            source: "run".to_owned(),
            names: &[],
            status: Status::Decided,
            count: Some(0),
            truncated: Some(true),
            evidence: vec!["site".to_owned()],
        },
    );

    assert_eq!(
        table.broken.as_deref(),
        Some("a decided call does not prove an empty target set")
    );
    assert!(table.edges.is_empty());
}

fn known(table: &mut Symbols, name: &str, kind: EntityKind) -> String {
    let id = format!("SYM-{name}");
    table.push(Entity::named(id.clone(), kind, name, Vec::new()));
    id
}

fn resolved_call(table: &mut Symbols, names: &[String], count: i64, truncated: bool) -> bool {
    edge(
        table,
        Site {
            reason: None,
            fact_id: Some("SITE-run".to_owned()),
            kind: RelationshipKind::Calls,
            source: "run".to_owned(),
            names,
            status: Status::Resolved,
            count: Some(count),
            truncated: Some(truncated),
            evidence: vec!["site".to_owned()],
        },
    )
}

/// The candidates stay on the record; the edge keeps its link to it and states no target.
fn assert_candidate_only(table: &Symbols) {
    let edge = &table.edges[0];
    assert!(table.broken.is_none());
    assert_eq!(edge.resolution, ResolutionKind::Partial);
    assert!(edge.target.is_none());
    assert_eq!(edge.fact_id.as_deref(), Some("SITE-run"));
    assert_eq!(edge.evidence, vec!["site".to_owned()]);
}

#[test]
fn a_complete_unique_candidate_is_an_exact_target() {
    let mut table = Symbols::default();
    let id = known(&mut table, "pkg.helper", EntityKind::Function);

    assert!(resolved_call(
        &mut table,
        &["pkg.helper".to_owned()],
        1,
        false
    ));

    assert!(table.broken.is_none());
    assert_eq!(table.edges[0].resolution, ResolutionKind::Resolved);
    assert_eq!(table.edges[0].target.as_deref(), Some(id.as_str()));
}

#[test]
fn one_delivered_candidate_of_two_is_not_an_exact_target() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.helper", EntityKind::Function);

    assert!(!resolved_call(
        &mut table,
        &["pkg.helper".to_owned()],
        2,
        false
    ));

    assert_candidate_only(&table);
}

#[test]
fn a_truncated_candidate_list_is_not_an_exact_target() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.helper", EntityKind::Function);

    assert!(!resolved_call(
        &mut table,
        &["pkg.helper".to_owned()],
        1,
        true
    ));

    assert_candidate_only(&table);
}

#[test]
fn two_names_with_one_known_entity_are_not_an_exact_target() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.helper", EntityKind::Function);
    let names = ["pkg.helper".to_owned(), "pkg.unscanned".to_owned()];

    assert!(!resolved_call(&mut table, &names, 2, false));

    assert_candidate_only(&table);
}

#[test]
fn two_copies_of_one_name_are_not_an_exact_target() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.helper", EntityKind::Function);
    let names = ["pkg.helper".to_owned(), "pkg.helper".to_owned()];

    assert!(!resolved_call(&mut table, &names, 2, false));

    assert_candidate_only(&table);
}

#[test]
fn a_reference_without_a_candidate_count_is_not_an_exact_target() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.helper", EntityKind::Function);
    let names = ["pkg.helper".to_owned()];

    let complete = edge(
        &mut table,
        Site {
            reason: None,
            fact_id: Some("SITE-run".to_owned()),
            kind: RelationshipKind::References,
            source: "run".to_owned(),
            names: &names,
            status: Status::Resolved,
            count: None,
            truncated: None,
            evidence: vec!["site".to_owned()],
        },
    );

    assert!(!complete);
    assert_candidate_only(&table);
}

#[test]
fn a_construction_of_an_incomplete_call_is_not_an_exact_target() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.Shop", EntityKind::Class);
    let mut call = CallData::new(
        "Shop".to_owned(),
        (ModuleName::new("pkg".to_owned()), "pkg.run".to_owned()),
        Status::Resolved,
        vec!["pkg.Shop".to_owned()],
    );
    call.candidate_count = 2;
    let found = Construction {
        candidates_truncated: false,
        reason: "written class name".to_owned(),
        status: Status::Resolved,
        targets: vec!["pkg.Shop".to_owned()],
    };

    for complete in [true, false] {
        table.edges.clear();
        construction(&mut table, (&call, complete, &found), ("run", &[]), &[]);
        assert!(table.broken.is_none());
        let expected = if complete {
            ResolutionKind::Resolved
        } else {
            ResolutionKind::Partial
        };
        assert_eq!(table.edges[0].resolution, expected);
        assert_eq!(table.edges[0].target.is_some(), complete);
    }
}
