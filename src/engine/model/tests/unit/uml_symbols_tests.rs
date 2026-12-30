// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The base receipt of a class (`_coverage` of release 4.0.1): a missing base is FAIL only when
//! each base of the class, and of each class inside it, resolves (AD-512).

use archkeel_contract::EntityKind;

use crate::symbols::{BaseReceipt, Entity, Symbols};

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
    for (class, resolved) in [("outer", outer), ("inner", inner)] {
        table.bases.insert(
            class.to_owned(),
            BaseReceipt {
                resolved,
                stable_owner: false,
            },
        );
    }
    table
}

#[test]
fn a_class_with_resolved_bases_and_resolved_inner_classes_has_the_receipt() {
    assert!(table(true, true).bases_complete("outer", true));
}

#[test]
fn an_unresolved_base_of_the_class_or_of_a_class_inside_it_takes_the_receipt() {
    assert!(!table(false, true).bases_complete("outer", true));
    assert!(!table(true, false).bases_complete("outer", true));
}

#[test]
fn an_unresolved_base_of_a_class_that_does_not_lie_inside_the_class_does_not_take_it() {
    assert!(!table(true, false).bases_complete("inner", true));
    let mut other = table(true, true);
    other.bases.insert(
        "elsewhere".to_owned(),
        BaseReceipt {
            resolved: false,
            stable_owner: false,
        },
    );
    assert!(other.bases_complete("outer", true));
}

#[test]
fn a_class_without_a_receipt_has_none() {
    assert!(!Symbols::default().bases_complete("outer", true));
}

#[test]
fn a_stable_owner_proves_base_coverage_without_a_member_inventory() {
    let mut found = table(true, true);
    assert!(!found.bases_complete("outer", false));
    found.bases.get_mut("outer").unwrap().stable_owner = true;
    assert!(found.bases_complete("outer", false));
    found.bases.get_mut("outer").unwrap().resolved = false;
    assert!(!found.bases_complete("outer", false));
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
        exhaustive: false,
        open_member: None,
        reason: None,
        fact_id: None,
        kind: RelationshipKind::Calls,
        source: "sym:caller".to_owned(),
        target: Some("ref:shop.model.Order.total".to_owned()),
        candidates: Vec::new(),
        resolution: ResolutionKind::Resolved,
        evidence: Vec::new(),
    });
    consumer.edges.push(Edge {
        exhaustive: false,
        open_member: None,
        reason: None,
        fact_id: None,
        kind: RelationshipKind::Calls,
        source: "sym:caller".to_owned(),
        target: Some("ref:shared.dup".to_owned()),
        candidates: Vec::new(),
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

#[test]
fn join_keeps_each_candidate_of_a_complete_list() {
    use crate::symbols::Edge;
    use archkeel_contract::{RelationshipKind, ResolutionKind};

    let method =
        |id: &str, name| Entity::named(id.to_owned(), EntityKind::Method, name, Vec::new());
    let mut consumer = Symbols::default();
    for name in ["shop.Order.total", "shop.Dup.total", "lib.Outside.total"] {
        let mut entity = method(&format!("ref:{name}"), name);
        entity.kind = EntityKind::Symbol;
        entity.defined = false;
        consumer.insert(entity, true);
    }
    let edge = |candidates: [&str; 2]| Edge {
        exhaustive: true,
        open_member: None,
        reason: None,
        fact_id: None,
        kind: RelationshipKind::References,
        source: "sym:reader".to_owned(),
        target: None,
        candidates: candidates.map(str::to_owned).to_vec(),
        resolution: ResolutionKind::Partial,
        evidence: Vec::new(),
    };
    consumer.edges = vec![
        edge(["ref:shop.Order.total", "ref:lib.Outside.total"]),
        edge(["ref:shop.Order.total", "ref:shop.Dup.total"]),
    ];
    let mut provider = Symbols::default();
    provider.push(method("sym:order", "shop.Order.total"));
    provider.push(method("sym:dup1", "shop.Dup.total"));
    let mut third = Symbols::default();
    third.push(method("sym:dup2", "shop.Dup.total"));

    let joined = Symbols::join(vec![consumer, provider, third]);
    let (unique, ambiguous) = (&joined.edges[0], &joined.edges[1]);
    assert_eq!(unique.candidates, ["sym:order", "ref:lib.Outside.total"]);
    assert!(unique.exhaustive);
    assert!(unique.candidates.iter().all(|id| joined.get(id).is_some()));
    assert!(!ambiguous.exhaustive);
}

#[test]
fn insert_refuses_duplicate_entity_id_without_overwriting_by_id() {
    let mut table = Symbols::default();
    table.push(Entity::named(
        "ATTR-dup".to_owned(),
        EntityKind::Attribute,
        "shop.a.One.field",
        Vec::new(),
    ));
    table.push(Entity::named(
        "ATTR-dup".to_owned(),
        EntityKind::Attribute,
        "shop.a.Two.field",
        Vec::new(),
    ));
    assert!(table.broken.is_some());
    assert_eq!(table.entities().len(), 1);
    assert_eq!(
        table.get("ATTR-dup").map(|entity| entity.name.as_str()),
        Some("shop.a.One.field")
    );
}

#[test]
fn join_refuses_duplicate_entity_id_across_parts() {
    let mut part_one = Symbols::default();
    part_one.push(Entity::named(
        "ATTR-shared".to_owned(),
        EntityKind::Attribute,
        "shop.part1.Order.total",
        Vec::new(),
    ));
    let mut part_two = Symbols::default();
    part_two.push(Entity::named(
        "ATTR-shared".to_owned(),
        EntityKind::Attribute,
        "shop.part2.Invoice.total",
        Vec::new(),
    ));

    let joined = Symbols::join(vec![part_one, part_two]);
    assert!(
        joined
            .broken
            .as_deref()
            .is_some_and(|why| why.contains("duplicate symbol id across parts: ATTR-shared")),
        "{:?}",
        joined.broken
    );
    assert_eq!(
        joined
            .entities()
            .iter()
            .filter(|entity| entity.id == "ATTR-shared")
            .count(),
        1
    );
    assert_eq!(
        joined.get("ATTR-shared").map(|entity| entity.name.as_str()),
        Some("shop.part1.Order.total")
    );
}

#[test]
fn join_excludes_non_resolvable_refscope_from_cross_part_rebind() {
    use crate::symbols::Edge;
    use archkeel_contract::{RelationshipKind, ResolutionKind};

    let mut part_one = Symbols::default();
    let mut module = Entity::named(
        "module:app.consumer".to_owned(),
        EntityKind::Module,
        "app.consumer",
        Vec::new(),
    );
    module.defined = true;
    part_one.push(module);

    let mut scope_mod = Entity::named(
        "refscope:S1".to_owned(),
        EntityKind::Symbol,
        "app.consumer",
        Vec::new(),
    );
    scope_mod.defined = false;
    scope_mod.parent = Some("module:app.consumer".to_owned());
    part_one.insert(scope_mod, false);

    let mut scope_member = Entity::named(
        "refscope:S2".to_owned(),
        EntityKind::Symbol,
        "app.consumer.Cls.meth",
        Vec::new(),
    );
    scope_member.defined = false;
    scope_member.parent = Some("module:app.consumer".to_owned());
    part_one.insert(scope_member, false);

    let mut part_two = Symbols::default();
    let mut ref_mod = Entity::named(
        "ref:app.consumer".to_owned(),
        EntityKind::Symbol,
        "app.consumer",
        Vec::new(),
    );
    ref_mod.defined = false;
    part_two.push(ref_mod);

    let mut ref_member = Entity::named(
        "ref:app.consumer.Cls.meth".to_owned(),
        EntityKind::Symbol,
        "app.consumer.Cls.meth",
        Vec::new(),
    );
    ref_member.defined = false;
    part_two.push(ref_member);

    let edge = |target: &str| Edge {
        exhaustive: false,
        open_member: None,
        reason: None,
        fact_id: None,
        kind: RelationshipKind::References,
        source: "ref:caller".to_owned(),
        target: Some(target.to_owned()),
        candidates: Vec::new(),
        resolution: ResolutionKind::Resolved,
        evidence: Vec::new(),
    };
    part_two.edges.push(edge("ref:app.consumer"));
    part_two.edges.push(edge("ref:app.consumer.Cls.meth"));

    let joined = Symbols::join(vec![part_one, part_two]);
    assert!(joined.broken.is_none(), "{:?}", joined.broken);
    assert_eq!(
        joined.edges[0].target.as_deref(),
        Some("module:app.consumer")
    );
    assert_eq!(joined.edges[0].resolution, ResolutionKind::Resolved);
    assert_eq!(
        joined.edges[1].target.as_deref(),
        Some("ref:app.consumer.Cls.meth")
    );
    assert_ne!(joined.edges[1].target.as_deref(), Some("refscope:S2"));
}
