// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The base receipt of a class (`_coverage` of release 4.0.1): a missing base is FAIL only when
//! each base of the class, and of each class inside it, resolves (AD-512).

use archkeel_contract::EntityKind;

use crate::symbols::{Entity, Symbols};

/// A table with the class `outer` and the class `inner` inside it, with their base receipts.
fn table(outer: bool, inner: bool) -> Symbols {
    let mut table = Symbols::default();
    let class = |id: &str, parent: Option<&str>| {
        let mut entity = Entity::named(id.to_owned(), EntityKind::Class, id, Vec::new());
        entity.parent = parent.map(str::to_owned);
        entity
    };
    table.push(class("outer", None));
    table.push(class("inner", Some("outer")));
    table.bases.insert("outer".to_owned(), outer);
    table.bases.insert("inner".to_owned(), inner);
    table
}

#[test]
fn a_class_with_resolved_bases_and_resolved_inner_classes_has_the_receipt() {
    assert!(table(true, true).bases_complete("outer"));
}

#[test]
fn an_unresolved_base_of_the_class_or_of_a_class_inside_it_takes_the_receipt() {
    assert!(!table(false, true).bases_complete("outer"));
    assert!(!table(true, false).bases_complete("outer"));
}

#[test]
fn an_unresolved_base_of_a_class_that_does_not_lie_inside_the_class_does_not_take_it() {
    assert!(!table(true, false).bases_complete("inner"));
    let mut other = table(true, true);
    other.bases.insert("elsewhere".to_owned(), false);
    assert!(other.bases_complete("outer"));
}

#[test]
fn a_class_without_a_receipt_has_none() {
    assert!(!Symbols::default().bases_complete("outer"));
}

#[test]
fn join_rebinds_cross_part_ref_targets_to_defined_entities_and_marks_ambiguous_partial() {
    use crate::symbols::Edge;
    use archkeel_contract::{RelationshipKind, ResolutionKind};

    let mut consumer = Symbols::default();
    let mut caller = Entity::named(
        "sym:caller".to_owned(),
        EntityKind::Function,
        "shop.app.run",
        Vec::new(),
    );
    caller.defined = true;
    consumer.push(caller);

    let mut ref_method = Entity::named(
        "ref:shop.model.Order.total".to_owned(),
        EntityKind::Symbol,
        "shop.model.Order.total",
        Vec::new(),
    );
    ref_method.defined = false;
    consumer.push(ref_method);

    let mut ref_dup = Entity::named(
        "ref:shared.dup".to_owned(),
        EntityKind::Symbol,
        "shared.dup",
        Vec::new(),
    );
    ref_dup.defined = false;
    consumer.push(ref_dup);

    consumer.edges.push(Edge {
        reason: None,
        fact_id: None,
        kind: RelationshipKind::Calls,
        source: "sym:caller".to_owned(),
        target: Some("ref:shop.model.Order.total".to_owned()),
        resolution: ResolutionKind::Resolved,
        evidence: Vec::new(),
    });
    consumer.edges.push(Edge {
        reason: None,
        fact_id: None,
        kind: RelationshipKind::Calls,
        source: "sym:caller".to_owned(),
        target: Some("ref:shared.dup".to_owned()),
        resolution: ResolutionKind::Resolved,
        evidence: Vec::new(),
    });

    let mut provider = Symbols::default();
    let mut method = Entity::named(
        "sym:order_total".to_owned(),
        EntityKind::Method,
        "shop.model.Order.total",
        Vec::new(),
    );
    method.parent = Some("sym:order".to_owned());
    provider.push(method);

    let mut dup_one = Entity::named(
        "sym:dup1".to_owned(),
        EntityKind::Function,
        "shared.dup",
        Vec::new(),
    );
    dup_one.parent = None;
    provider.push(dup_one);

    let mut third = Symbols::default();
    third.push(Entity::named(
        "sym:dup2".to_owned(),
        EntityKind::Function,
        "shared.dup",
        Vec::new(),
    ));

    let joined = Symbols::join(vec![consumer, provider, third]);
    assert_eq!(joined.edges.len(), 2);
    assert_eq!(joined.edges[0].resolution, ResolutionKind::Resolved);
    assert_eq!(joined.edges[0].target.as_deref(), Some("sym:order_total"));
    assert_eq!(joined.edges[1].resolution, ResolutionKind::Partial);
    assert!(joined.edges[1].target.is_none());
}
