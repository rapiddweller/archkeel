// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{bases, edge, source, Site};
use crate::symbol_values::construction;
use crate::symbols::{Entity, Symbols};
use archkeel_contract::{EntityKind, RelationshipKind, ResolutionKind};
use archkeel_facts::data::{CallData, ClassData, Declared};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{BaseDeclaration, Construction, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, ClassKind, InheritanceKind, Status};
use archkeel_facts::{Record, SymbolFact};

#[test]
fn a_decided_call_without_targets_is_not_applicable() {
    let mut table = Symbols::default();
    edge(
        &mut table,
        Site {
            open_member: None,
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
            open_member: None,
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
            open_member: None,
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

/// True when the site becomes an exact edge.
fn resolved_call(table: &mut Symbols, names: &[String], count: i64, truncated: bool) -> bool {
    let resolution = edge(
        table,
        Site {
            open_member: None,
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
    );
    resolution == Some(ResolutionKind::Resolved)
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

    let resolution = edge(
        &mut table,
        Site {
            open_member: None,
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

    assert_eq!(resolution, Some(ResolutionKind::Partial));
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

#[test]
fn a_reference_without_the_truncation_flag_is_not_an_exact_target() {
    for (truncated, exact) in [(None, false), (Some(false), true)] {
        let mut table = Symbols::default();
        let id = known(&mut table, "pkg.helper", EntityKind::Function);
        let names = ["pkg.helper".to_owned()];
        edge(
            &mut table,
            Site {
                open_member: None,
                reason: None,
                fact_id: Some("SITE-run".to_owned()),
                kind: RelationshipKind::References,
                source: "run".to_owned(),
                names: &names,
                status: Status::Resolved,
                count: Some(1),
                truncated,
                evidence: vec!["site".to_owned()],
            },
        );
        if exact {
            assert_eq!(table.edges[0].resolution, ResolutionKind::Resolved);
            assert_eq!(table.edges[0].target.as_deref(), Some(id.as_str()));
        } else {
            assert_candidate_only(&table);
        }
    }
}

/// One base of a class: a written name with its count and its truncation flag.
fn base(
    kind: InheritanceKind,
    target: &str,
    count: i64,
    truncated: Option<bool>,
) -> BaseDeclaration {
    BaseDeclaration {
        candidate_count: count,
        candidates_truncated: truncated,
        evidence_ids: vec![EvidenceId::new("EVD-base")],
        expression: target.to_owned(),
        id: FactId::new(format!("BASE-{target}")),
        reason: None,
        relationship_kind: kind,
        status: Status::Resolved,
        targets: vec![target.to_owned()],
    }
}

/// A class record with its bases, and its entity in the table under `parent`.
fn class(table: &mut Symbols, name: &str, parent: Option<&str>, found: Vec<BaseDeclaration>) {
    let mut entity = Entity::named(name.to_owned(), EntityKind::Class, name, Vec::new());
    entity.parent = parent.map(str::to_owned);
    table.push(entity);
    let header = Declared {
        module: ModuleName::new("pkg"),
        package: PackageName::new("pkg"),
        name: name.to_owned(),
        qualified_name: name.to_owned(),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: VisibilityDetail {
            basis: "declared".to_owned(),
            kind: "public".to_owned(),
            spelling: String::new(),
        },
    };
    let mut data = ClassData::declared(header, ClassKind::Class);
    data.base_declarations = found;
    let record = Record::fact(
        FactId::new(name),
        Area::Source,
        name.to_owned(),
        vec![name.to_owned()],
        vec![EvidenceId::new("EVD-class")],
        SymbolFact::Class(data.clone()),
    );
    bases(table, &record, &data);
}

#[test]
fn complete_bases_of_each_kind_give_the_base_receipt() {
    let mut table = Symbols::default();
    known(&mut table, "pkg.Base", EntityKind::Class);
    known(&mut table, "pkg.Port", EntityKind::Interface);
    known(&mut table, "pkg.Trace", EntityKind::Mixin);
    let found = vec![
        base(InheritanceKind::Inherits, "pkg.Base", 1, Some(false)),
        base(InheritanceKind::Realizes, "pkg.Port", 1, Some(false)),
        base(InheritanceKind::MixesIn, "pkg.Trace", 1, Some(false)),
    ];
    class(&mut table, "pkg.Shop", None, found);
    class(&mut table, "pkg.Shop.Inner", Some("pkg.Shop"), Vec::new());

    assert!(table.broken.is_none());
    assert_eq!(
        table.edges.iter().map(|edge| edge.kind).collect::<Vec<_>>(),
        [
            RelationshipKind::Inherits,
            RelationshipKind::Realizes,
            RelationshipKind::MixesIn,
        ]
    );
    assert!(table
        .edges
        .iter()
        .all(|e| e.resolution == ResolutionKind::Resolved));
    assert!(table.bases_complete("pkg.Shop", true));
}

#[test]
fn a_partial_base_of_another_kind_takes_the_base_receipt() {
    for partial in [
        base(InheritanceKind::Realizes, "pkg.Port", 2, Some(false)),
        base(InheritanceKind::Realizes, "pkg.Port", 1, None),
    ] {
        let mut table = Symbols::default();
        known(&mut table, "pkg.Base", EntityKind::Class);
        known(&mut table, "pkg.Port", EntityKind::Interface);
        let found = vec![
            base(InheritanceKind::Inherits, "pkg.Base", 1, Some(false)),
            partial,
        ];
        class(&mut table, "pkg.Shop", None, found);

        assert_eq!(table.edges[1].resolution, ResolutionKind::Partial);
        assert!(!table.bases_complete("pkg.Shop", true));
    }
}

#[test]
fn a_partial_base_of_a_nested_class_takes_the_base_receipt_of_its_owner() {
    for partial in [
        base(InheritanceKind::Inherits, "pkg.Base", 2, Some(false)),
        base(InheritanceKind::MixesIn, "pkg.Trace", 1, None),
    ] {
        let mut table = Symbols::default();
        known(&mut table, "pkg.Base", EntityKind::Class);
        known(&mut table, "pkg.Trace", EntityKind::Mixin);
        let complete = vec![base(InheritanceKind::Inherits, "pkg.Base", 1, Some(false))];
        class(&mut table, "pkg.Shop", None, complete);
        class(
            &mut table,
            "pkg.Shop.Inner",
            Some("pkg.Shop"),
            vec![partial],
        );

        assert_eq!(table.edges[1].resolution, ResolutionKind::Partial);
        assert!(!table.bases_complete("pkg.Shop.Inner", true));
        assert!(!table.bases_complete("pkg.Shop", true));
    }
}

/// Python: `def clock()` in `app/tools/__init__.py` has the full name of the file `clock.py`.
#[test]
fn code_outside_each_definition_runs_in_its_module() {
    let table_of = |kind| {
        let mut table = Symbols::default();
        table.push(Entity::named(
            "module:app.clock".to_owned(),
            EntityKind::Module,
            "app.clock",
            Vec::new(),
        ));
        known(&mut table, "app.clock", kind);
        table
    };
    let own = Nullable::Value(FactId::new("SYM-app.clock"));
    for kind in [EntityKind::Function, EntityKind::Class] {
        for (module, declared, expected) in [
            ("app.clock", &Nullable::Absent, Some("module:app.clock")),
            ("app", &own, Some("SYM-app.clock")),
            // The record names another module, so the scope can be the definition: no guess.
            ("app", &Nullable::Absent, None),
        ] {
            let mut table = table_of(kind);
            let module_name = ModuleName::new(module.to_owned());
            let written = (Some(&module_name), "app.clock");
            let found = source(&mut table, "SITE", written, declared);
            assert_eq!(found.as_deref(), expected, "{module}");
            assert_eq!(table.broken.is_none(), expected.is_some(), "{module}");
        }
    }
}

#[test]
fn two_definitions_with_one_id_in_one_file_are_refused() {
    let mut table = Symbols::default();
    known(&mut table, "app.clock", EntityKind::Function);
    known(&mut table, "app.clock", EntityKind::Function);
    assert_eq!(
        table.broken.as_deref(),
        Some("duplicate symbol id: SYM-app.clock")
    );
}

#[test]
fn a_call_target_is_the_function_and_not_the_module_with_its_name() {
    let name = "app.page.clock".to_owned();
    let mut table = Symbols::default();
    let module = known(&mut table, &name, EntityKind::Module);
    // A function without a record: the target is the name, not the module.
    let names = std::slice::from_ref(&name);
    assert!(resolved_call(&mut table, names, 1, false));
    assert_eq!(
        table.edges.pop().unwrap().target.as_deref(),
        Some("ref:app.page.clock")
    );
    let mut table = Symbols::default();
    known(&mut table, &name, EntityKind::Module);
    let mut function = Entity::named("first".into(), EntityKind::Function, &name, Vec::new());
    function.defined = true;
    table.push(function);
    assert!(resolved_call(
        &mut table,
        std::slice::from_ref(&name),
        1,
        false
    ));
    assert_eq!(table.edges[0].target.as_deref(), Some("first"));
    assert_ne!(table.edges[0].target, Some(module));

    let second = Entity::named("second".into(), EntityKind::Function, &name, Vec::new());
    table.push(second);
    assert!(!resolved_call(&mut table, &[name], 1, false));
    assert!(table.edges[1].target.is_none());
}

#[test]
fn missing_source_declaration_links_only_to_existing_module() {
    let mut table = Symbols::default();
    table.push(Entity::named(
        "module:demo.reader.read".to_owned(),
        EntityKind::Module,
        "demo.reader.read",
        Vec::new(),
    ));
    let mod_name = ModuleName::new("demo.reader.read".to_owned());
    let id = source(
        &mut table,
        "S1",
        (Some(&mod_name), "demo.reader.read"),
        &Nullable::Null,
    )
    .unwrap();
    let entity = table.get(&id).unwrap();
    assert!(!entity.defined);
    assert_eq!(entity.parent.as_deref(), Some("module:demo.reader.read"));
    assert!(table
        .ancestors(&id)
        .contains(&"module:demo.reader.read".to_owned()));
    assert!(!table.named("demo.reader.read").contains(&id));
    let missing = ModuleName::new("demo.missing".to_owned());
    let id2 = source(
        &mut table,
        "S2",
        (Some(&missing), "demo.missing"),
        &Nullable::Null,
    )
    .unwrap();
    assert_eq!(table.get(&id2).unwrap().parent, None);
}
