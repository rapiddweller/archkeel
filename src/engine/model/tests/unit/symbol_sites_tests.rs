// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{edge, Site};
use crate::symbols::Symbols;
use archkeel_contract::{RelationshipKind, ResolutionKind};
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
