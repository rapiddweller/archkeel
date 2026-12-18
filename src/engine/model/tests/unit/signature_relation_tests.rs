// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{DeclaredSignature, DeclaredType, EntityKind};

use super::{relate, SignatureRelation};
use crate::symbols::{Entity, Signature, Symbols};

fn declared(binding: Option<&str>) -> DeclaredSignature {
    DeclaredSignature {
        component: "c".to_owned(),
        operation: "api.run".to_owned(),
        declaration: "provides.api.run".to_owned(),
        binding: binding.map(str::to_owned),
        parameters: Vec::new(),
        returns: DeclaredType::Name("unit".to_owned()),
        is_async: false,
        errors: Vec::new(),
    }
}

fn entity(id: &str, name: &str, complete: bool, defined: bool) -> Entity {
    let mut entity = Entity::named(id.to_owned(), EntityKind::Function, name, Vec::new());
    entity.defined = defined;
    entity.signature = complete.then(|| Signature {
        parameters: Vec::new(),
        returns: None,
        returns_shape: None,
    });
    entity
}

fn table(entities: Vec<Entity>) -> Symbols {
    let mut symbols = Symbols::default();
    for item in entities {
        symbols.push(item);
    }
    symbols
}

fn kind(binding: Option<&str>, symbols: Option<&Symbols>) -> String {
    let list = [declared(binding)];
    let related = relate(&list, symbols);
    match &related[0].relation {
        SignatureRelation::BindingMissing => "binding-missing",
        SignatureRelation::NoSymbolTable => "no-table",
        SignatureRelation::NoObserved { .. } => "no-observed",
        SignatureRelation::UnprovenBinding { .. } => "unproven-binding",
        SignatureRelation::Ambiguous(_) => "ambiguous",
        SignatureRelation::ObservedIncomplete(_) => "incomplete",
        SignatureRelation::Matched(_) => "matched",
    }
    .to_owned()
}

#[test]
fn each_state_of_a_binding_has_its_own_relation() {
    let symbols = table(vec![
        entity("a", "app.run", true, true),
        entity("b", "app.partial", false, true),
        entity("c", "app.twice", true, true),
        entity("d", "app.twice", true, true),
        entity("e", "app.referenced", true, false),
    ]);
    let cases = [
        (None, "binding-missing"),
        (Some("app:run"), "matched"),
        (Some("app:partial"), "incomplete"),
        (Some("app:twice"), "ambiguous"),
        (Some("app:absent"), "no-observed"),
        // A name that a site only refers to is not an observed definition.
        (Some("app:referenced"), "no-observed"),
    ];
    for (binding, expected) in cases {
        assert_eq!(kind(binding, Some(&symbols)), expected, "{binding:?}");
    }
}

#[test]
fn a_matched_relation_holds_the_observed_entity_and_its_signature() {
    let symbols = table(vec![entity("a", "app.Service.run", true, true)]);
    let list = [declared(Some("app:Service.run"))];
    let related = relate(&list, Some(&symbols));
    assert!(
        matches!(related[0].relation, SignatureRelation::Matched(_)),
        "{:?}",
        related[0].relation
    );
    let SignatureRelation::Matched(found) = &related[0].relation else {
        return;
    };
    assert_eq!((found.id.as_str(), found.signature.is_some()), ("a", true));
    assert_eq!(related[0].declared.operation, "api.run");
}

#[test]
fn a_missing_or_refused_table_relates_nothing() {
    assert_eq!(kind(Some("app:run"), None), "no-table");
    let mut refused = table(vec![entity("a", "app.run", true, true)]);
    refused.refuse("a record that the reference engine refuses");
    assert_eq!(kind(Some("app:run"), Some(&refused)), "no-table");
    // A binding is missing before a table is: the declaration is the first fact.
    assert_eq!(kind(None, None), "binding-missing");
}

#[test]
fn the_pairs_keep_the_order_of_the_declaration() {
    let symbols = table(vec![entity("a", "app.run", true, true)]);
    let list = [
        declared(Some("app:run")),
        declared(None),
        declared(Some("app:x")),
    ];
    let order: Vec<_> = relate(&list, Some(&symbols))
        .iter()
        .map(|pair| pair.declared.binding.clone())
        .collect();
    assert_eq!(
        order,
        [Some("app:run".to_owned()), None, Some("app:x".to_owned())]
    );
}

#[test]
fn missing_definition_coverage_distinguishes_clean_scanned_module_from_gapped_or_unscanned() {
    use crate::edges::tests::golden;
    use crate::{Graph, Need, Needs, Producer, Settings, TrojanHorses};
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::{GapFact, Record};

    let build = |with_gap: bool| {
        let mut reply = golden().expect("fixture reply");
        reply.facts.profile = Profile::Rust;
        reply.facts.adapter.name = Profile::Rust.as_str().to_owned();
        if with_gap {
            let mod_name = reply.facts.files[0].module.as_str().to_owned();
            reply.facts.coverage.full_scope = false;
            let gap: Record<GapFact> = Record {
                id: archkeel_facts::ids::FactId::new("GAP-test-1"),
                evidence_class: archkeel_facts::vocab::EvidenceClass::Unknown,
                area: archkeel_facts::vocab::Area::Source,
                title: "unread macro".to_owned(),
                subjects: vec![mod_name.clone()],
                evidence_ids: Vec::new(),
                fact_ids: Vec::new(),
                data: GapFact::collection("unread macro", &mod_name),
            };
            reply.facts.coverage.gaps.push(gap.clone());
            if let Some(archkeel_facts::Section::Unknowns(records)) = reply
                .facts
                .sections
                .iter_mut()
                .find(|s| matches!(s, archkeel_facts::Section::Unknowns(_)))
            {
                records.push(gap);
            } else {
                reply
                    .facts
                    .sections
                    .push(archkeel_facts::Section::Unknowns(vec![gap]));
            }
        }
        let mod_name = reply.facts.files[0].module.as_str().to_owned();
        let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
        let settings = Settings::new("shop".to_owned(), Profile::Rust.as_str().to_owned(), vec![])
            .with_roots(vec!["src".to_owned()])
            .with_producer(Producer::Trusted);
        let graph = Graph::derive_for(
            &ingested,
            settings,
            &Needs::from_reasons([Need::SignatureConformity]),
            TrojanHorses::default(),
        )
        .expect("graph");
        (graph, mod_name)
    };

    let (clean, mod_name) = build(false);
    let absent_in_scanned = [declared(Some(&format!("{mod_name}:does_not_exist")))];
    let rel = super::relate_in_graph(&absent_in_scanned, &clean);
    assert!(
        matches!(
            rel[0].relation,
            SignatureRelation::NoObserved {
                complete_coverage: true,
                ..
            }
        ),
        "{:?}",
        rel[0].relation
    );

    let absent_unscanned = [declared(Some("shop.unscanned_mod:does_not_exist"))];
    let rel_unscanned = super::relate_in_graph(&absent_unscanned, &clean);
    assert!(
        matches!(
            rel_unscanned[0].relation,
            SignatureRelation::NoObserved {
                complete_coverage: false,
                ..
            }
        ),
        "{:?}",
        rel_unscanned[0].relation
    );

    let (gapped, mod_name_gap) = build(true);
    let absent_in_gapped = [declared(Some(&format!("{mod_name_gap}:does_not_exist")))];
    let rel_gap = super::relate_in_graph(&absent_in_gapped, &gapped);
    assert!(
        matches!(
            rel_gap[0].relation,
            SignatureRelation::NoObserved {
                complete_coverage: false,
                ..
            }
        ),
        "{:?}",
        rel_gap[0].relation
    );
}

#[test]
fn non_callable_declaration_matches_without_signature() {
    use crate::edges::tests::golden;
    use crate::{Graph, Need, Needs, Producer, Settings, TrojanHorses};
    use archkeel_facts::envelope::Profile;

    let mut class_entity =
        Entity::named("t1".to_owned(), EntityKind::Class, "app.Item", Vec::new());
    class_entity.defined = true;
    let mut const_entity =
        Entity::named("c1".to_owned(), EntityKind::Constant, "app.MAX", Vec::new());
    const_entity.defined = true;
    const_entity.annotation = Some("usize".to_owned());
    let symbols = table(vec![class_entity, const_entity]);

    assert!(matches!(
        super::relation_of(Some("app:Item"), Some(&symbols), None, false),
        SignatureRelation::Matched(e) if e.kind == EntityKind::Class
    ));
    assert!(matches!(
        super::relation_of(Some("app:MAX"), Some(&symbols), None, false),
        SignatureRelation::Matched(e) if e.kind == EntityKind::Constant
    ));
    assert!(matches!(
        super::relation_of(Some("app:Item"), Some(&symbols), None, true),
        SignatureRelation::ObservedIncomplete(_)
    ));

    let mut reply = golden().expect("fixture reply");
    reply.facts.profile = Profile::Rust;
    reply.facts.adapter.name = Profile::Rust.as_str().to_owned();
    let mod_name = reply.facts.files[0].module.as_str().to_owned();
    let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
    let settings = Settings::new("shop".to_owned(), Profile::Rust.as_str().to_owned(), vec![])
        .with_roots(vec!["src".to_owned()])
        .with_producer(Producer::Trusted);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    assert!(matches!(
        super::declaration_in_graph(Some(&format!("{mod_name}:does_not_exist")), &graph),
        SignatureRelation::NoObserved {
            complete_coverage: true,
            ..
        }
    ));
    assert!(super::declaration_symbols(&graph, &mod_name).is_some());
}

#[test]
fn entity_has_fact_id_requires_defined_non_empty_match() {
    use archkeel_facts::ids::FactId;

    let defined = entity("SYM-1", "app.Order", true, true);
    assert!(defined.has_fact_id(&FactId::new("SYM-1")));
    assert!(!defined.has_fact_id(&FactId::new("SYM-2")));
    assert!(!defined.has_fact_id(&FactId::new("")));

    let referenced = entity("SYM-1", "app.Order", true, false);
    assert!(!referenced.has_fact_id(&FactId::new("SYM-1")));

    let empty = entity("", "app.Empty", true, true);
    assert!(!empty.has_fact_id(&FactId::new("")));
}
