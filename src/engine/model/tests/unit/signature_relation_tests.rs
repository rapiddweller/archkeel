// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{DeclaredSignature, DeclaredType, EntityKind};

use super::{relate, SignatureRelation};
use crate::missing_symbols::MissingSymbols;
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
        SignatureRelation::NoSymbolTable(_) => "no-table",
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
        reply.facts.written_sites = Some(archkeel_facts::door::WrittenSites {
            complete: true,
            ..archkeel_facts::door::WrittenSites::default()
        });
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
        let settings = Settings::new(
            "shop".to_owned(),
            Some(Profile::Rust.analysis_capabilities()),
            vec![],
        )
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
        super::relation_of(Some("app:Item"), Ok(&symbols), None, false),
        SignatureRelation::Matched(e) if e.kind == EntityKind::Class
    ));
    assert!(matches!(
        super::relation_of(Some("app:MAX"), Ok(&symbols), None, false),
        SignatureRelation::Matched(e) if e.kind == EntityKind::Constant
    ));
    assert!(matches!(
        super::relation_of(Some("app:Item"), Ok(&symbols), None, true),
        SignatureRelation::ObservedIncomplete(_)
    ));

    let mut reply = golden().expect("fixture reply");
    reply.facts.profile = Profile::Rust;
    reply.facts.adapter.name = Profile::Rust.as_str().to_owned();
    reply.facts.written_sites = Some(archkeel_facts::door::WrittenSites {
        complete: true,
        ..archkeel_facts::door::WrittenSites::default()
    });
    let mod_name = reply.facts.files[0].module.as_str().to_owned();
    let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        vec![],
    )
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
    assert!(matches!(
        super::declaration_symbols(&graph, &mod_name),
        Some(Ok(_))
    ));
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

fn resolved_entity<'a>(relation: &SignatureRelation<'a>) -> Option<&'a Entity> {
    match relation {
        SignatureRelation::Matched(e) | SignatureRelation::ObservedIncomplete(e) => Some(e),
        _ => None,
    }
}

fn graph_of(reply: archkeel_facts::envelope::Reply) -> crate::Graph {
    use crate::{Graph, Need, Needs, Producer, Settings, TrojanHorses};
    let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(ingested.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);
    let needs = Needs::from_reasons([Need::SignatureConformity]);
    Graph::derive_for(&ingested, settings, &needs, TrojanHorses::default()).expect("graph")
}

fn model_of(graph: crate::Graph) -> crate::Model {
    let json = serde_json::json!({ "schema_version": "3.26.0", "components": [], "rules": [] });
    let root = archkeel_contract::testing::root_node_of_rules_and_declarations(&json);
    let tree = archkeel_contract::testing::tree(&[("", root)]).expect("contract tree");
    crate::Model::of_directories(tree.comparison(), graph, None).expect("model")
}

fn assert_unique_id_storage(symbols: &Symbols) {
    assert_eq!(symbols.by_id.len(), symbols.entities().len());
    assert!(symbols
        .entities()
        .iter()
        .all(|s| symbols.get(&s.id).is_some_and(|i| std::ptr::eq(i, s))));
}

fn symbol_rows(
    sections: &mut [archkeel_facts::Section],
) -> &mut Vec<archkeel_facts::Record<archkeel_facts::SymbolFact>> {
    sections
        .iter_mut()
        .find_map(|s| match s {
            archkeel_facts::Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .expect("symbols section")
}

fn single_symbol_reply(base: &archkeel_facts::envelope::Reply) -> archkeel_facts::envelope::Reply {
    use archkeel_facts::ids::ModuleName;
    use archkeel_facts::{Section, SymbolFact};

    let mut reply = base.clone();
    let facts = &mut reply.facts;
    let path = "src/data/alias.ts";
    let module = "shop.src.data.alias";
    let qual = "shop.src.data.alias.AliasOrder";
    facts.evidence.truncate(1);
    facts.evidence[0].file = path.to_owned();
    let evd_id = facts.evidence[0].id.clone();
    facts.files.truncate(1);
    let f = &mut facts.files[0];
    f.rel_path = path.to_owned();
    f.module = ModuleName::new(module);
    f.evidence_id = evd_id.clone();
    f.all_exports.clear();
    f.stable_bindings.clear();
    facts.owned_files.clear();
    facts.imports.clear();
    facts.source_call_candidates.clear();
    facts.inputs.truncate(1);
    facts.inputs[0].path = path.to_owned();
    facts.inputs[0].role = archkeel_facts::envelope::Role::Selected;
    facts.coverage.files_parsed = 1;
    facts.coverage.files_read = 1;
    facts.coverage.full_scope = true;
    facts.coverage.gaps.clear();
    facts.coverage.measures = None;
    facts.coverage.selected_files = vec![path.to_owned()];
    let mut rec = symbol_rows(&mut facts.sections)[0].clone();
    rec.title = qual.to_owned();
    rec.subjects = vec![qual.to_owned()];
    rec.evidence_ids = vec![evd_id];
    if let SymbolFact::Class(cls) = &mut rec.data {
        cls.module = ModuleName::new(module);
        cls.name = "AliasOrder".to_owned();
        cls.qualified_name = qual.to_owned();
        cls.attribute_declarations.clear();
        cls.member_inventories
            .iter_mut()
            .for_each(|i| i.definition_ids.clear());
        cls.base_declarations.clear();
        cls.decorator_evidence_ids = None;
    }
    for section in &mut facts.sections {
        match section {
            Section::Imports(v) => v.clear(),
            Section::Unknowns(v) => v.clear(),
            Section::Calls(v) => v.clear(),
            Section::References(v) => v.clear(),
            Section::Bindings(v) => v.clear(),
            Section::Constructs(v) => v.clear(),
            Section::TypingSignals(v) => v.clear(),
            Section::Symbols(v) => *v = vec![rec.clone()],
        }
    }
    reply
}

#[test]
fn model_stores_one_entity_per_id_and_eval_paths_never_copy() {
    use archkeel_facts::door::{Binding, Configuration, WrittenSites};
    use archkeel_facts::ids::FactId;

    let mut reply = crate::edges::tests::golden().expect("fixture reply");
    let facade = reply.facts.files[2].module.as_str().to_owned();
    let repo_fn = "OrderRepository.load";
    let cases = [
        ("domain.order", "Order", "TSDEF-6c4b428bb51b9a4c", false),
        ("domain.repository", repo_fn, "TSDEF-9a9ca9c91388e6cf", true),
        ("main", "main", "TSDEF-1d5d0fc46e41a3b8", false),
    ];
    let bindings = cases
        .iter()
        .map(|(sub, item, id, _)| Binding {
            module: facade.clone(),
            name: item.rsplit('.').next().unwrap_or(item).to_owned(),
            exposed: true,
            identity: "nominal".to_owned(),
            original_identity: Some(format!("shop.src.{sub}_x2e_ts.{item}")),
            reexport_definition: Some(Ok(FactId::new(*id))),
        })
        .collect();
    reply.facts.written_sites = Some(WrittenSites {
        complete: true,
        unavailable: None,
        platform_coverage: Vec::new(),
        configurations: vec![Configuration {
            name: "default".to_owned(),
            bindings,
            sites: Vec::new(),
        }],
    });
    let model = model_of(graph_of(reply));
    let symbols = model
        .declaration_symbols("shop.src.domain.order_x2e_ts")
        .expect("owner")
        .expect("symbols");
    assert_unique_id_storage(symbols);

    for (sub, item, id, expect_complete) in cases {
        let pub_name = item.rsplit('.').next().unwrap_or(item);
        let (by_name, by_pub) = (
            format!("shop.src.{sub}_x2e_ts:{item}"),
            format!("{facade}:{pub_name}"),
        );
        let first_rel = model.related_declaration(Some(&by_name));
        assert!(matches!(first_rel, SignatureRelation::Matched(_)));
        let first = resolved_entity(&first_rel).expect("resolved");
        let second = resolved_entity(&model.related_declaration(Some(&by_name))).expect("resolved");
        let via_pub = resolved_entity(&model.related_declaration(Some(&by_pub))).expect("resolved");
        let stored = symbols.get(id).expect("stored entity");
        assert!(std::ptr::eq(first, second) && std::ptr::eq(first, via_pub));
        assert!(
            std::ptr::eq(first, stored)
                && symbols.entities().iter().any(|e| std::ptr::eq(first, e))
        );

        let sig_decl = [declared(Some(&by_name))];
        let sig_rels = model.related_signatures(&sig_decl);
        let rel = &sig_rels[0].relation;
        assert_eq!(
            expect_complete,
            matches!(rel, SignatureRelation::Matched(_))
        );
        assert_eq!(
            !expect_complete,
            matches!(rel, SignatureRelation::ObservedIncomplete(_))
        );
        assert!(std::ptr::eq(resolved_entity(rel).expect("resolved"), first));
    }
}

#[test]
fn duplicate_symbol_ids_cannot_create_two_copies_on_model_eval_path() {
    let mut dup_reply = crate::edges::tests::golden().expect("fixture reply");
    let rows = symbol_rows(&mut dup_reply.facts.sections);
    rows.push(rows[0].clone());
    assert!(archkeel_admission::ingest_typed(dup_reply).is_err());

    let reply = crate::edges::tests::golden().expect("fixture reply");
    let reply_two = single_symbol_reply(&reply);
    let joined = crate::Graph::join(vec![graph_of(reply), graph_of(reply_two)]).expect("joined");
    let raw = joined.raw_symbols().expect("raw symbol table");
    let broken = raw.broken.as_deref();
    assert!(broken.is_some_and(|w| w.contains("duplicate symbol id across parts")));
    assert_unique_id_storage(raw);
    let id = "TSDEF-6c4b428bb51b9a4c";
    assert_eq!(raw.entities().iter().filter(|e| e.id == id).count(), 1);

    let model = model_of(joined);
    let mod_name = "shop.src.domain.order_x2e_ts";
    assert!(matches!(
        model.declaration_symbols(mod_name),
        Some(Err(MissingSymbols::Refused(_)))
    ));
    let no_table = |b| {
        matches!(
            model.related_declaration(Some(b)),
            SignatureRelation::NoSymbolTable(MissingSymbols::Refused(_))
        )
    };
    assert!(no_table("shop.src.domain.order_x2e_ts:Order"));
    assert!(no_table("shop.src.data.alias:AliasOrder"));
}

fn callable_record(
    id: &str,
    file: &archkeel_facts::envelope::FileFact,
    name: &str,
    basis: &str,
    signature_complete: Option<bool>,
) -> archkeel_facts::Record<archkeel_facts::SymbolFact> {
    use archkeel_facts::data::{CallableData, Declared};
    use archkeel_facts::ids::{FactId, ModuleName, PackageName};
    use archkeel_facts::nested::VisibilityDetail;
    use archkeel_facts::vocab::{Area, EvidenceClass};
    use archkeel_facts::{Record, SymbolFact};

    let qualified_name = format!("{}.{name}", file.module.as_str());
    let header = Declared {
        module: ModuleName::new(file.module.as_str()),
        package: PackageName::new("shop"),
        name: name.to_owned(),
        qualified_name: qualified_name.clone(),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: VisibilityDetail {
            basis: basis.to_owned(),
            kind: "public".to_owned(),
            spelling: "pub".to_owned(),
        },
    };
    let mut callable = CallableData::declared(header, None);
    callable.signature_complete = signature_complete;
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::RepositoryTopology,
        title: name.to_owned(),
        subjects: vec![qualified_name],
        evidence_ids: vec![file.evidence_id.clone()],
        fact_ids: Vec::new(),
        data: SymbolFact::Function(callable),
    }
}

#[test]
fn missing_signature_complete_flag_yields_observed_incomplete() {
    use crate::edges::tests::golden;
    use crate::{Graph, Need, Needs, Producer, Settings, TrojanHorses};
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::Section;

    let mut reply = golden().expect("fixture reply");
    reply.facts.profile = Profile::Python;
    reply.facts.adapter.name = Profile::Python.as_str().to_owned();
    let file = reply.facts.files[0].clone();
    let rec = callable_record("SYM-sig-none", &file, "probe_fn", "declared", None);
    if let Some(Section::Symbols(rows)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        rows.push(rec);
    } else {
        reply.facts.sections.push(Section::Symbols(vec![rec]));
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    let binding = format!("{}:probe_fn", file.module.as_str());
    let list = [declared(Some(&binding))];
    let rows = super::relate_in_graph(&list, &graph);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(
        matches!(rows[0].relation, SignatureRelation::ObservedIncomplete(e) if e.signature.is_none()),
        "{:?}",
        rows[0].relation
    );
}

#[test]
fn missing_rust_written_sites_keeps_declaration_coverage_incomplete() {
    use crate::edges::tests::golden;
    use crate::{Graph, Need, Needs, Producer, Settings, TrojanHorses};
    use archkeel_facts::envelope::Profile;

    let mut reply = golden().expect("fixture reply");
    reply.facts.profile = Profile::Rust;
    reply.facts.adapter.name = Profile::Rust.as_str().to_owned();
    reply.facts.written_sites = None;
    let mod_name = reply.facts.files[0].module.as_str().to_owned();
    let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    assert!(graph.written_doors().is_none());
    let rel = super::declaration_in_graph(Some(&format!("{mod_name}:does_not_exist")), &graph);
    assert!(
        matches!(
            rel,
            SignatureRelation::NoObserved {
                complete_coverage: false,
                ..
            }
        ),
        "{rel:?}"
    );
}

#[test]
fn unread_symbol_name_blocks_coverage_without_published_inventory() {
    use crate::edges::tests::golden;
    use crate::{Graph, Need, Needs, Producer, Settings, TrojanHorses};
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::nested::VisibilityDetail;
    use archkeel_facts::Section;

    let mut reply = golden().expect("fixture reply");
    reply.facts.profile = Profile::Rust;
    reply.facts.adapter.name = Profile::Rust.as_str().to_owned();
    reply.facts.written_sites = Some(archkeel_facts::door::WrittenSites {
        complete: true,
        ..archkeel_facts::door::WrittenSites::default()
    });
    let file = reply.facts.files[0].clone();
    let rec = callable_record(
        "SYM-unread",
        &file,
        "unread_fn",
        VisibilityDetail::UNREAD_NAME,
        Some(false),
    );
    if let Some(Section::Symbols(rows)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        rows.push(rec);
    } else {
        reply.facts.sections.push(Section::Symbols(vec![rec]));
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    assert!(graph.published().is_none());
    let rel = super::declaration_in_graph(
        Some(&format!("{}:does_not_exist", file.module.as_str())),
        &graph,
    );
    assert!(
        matches!(
            rel,
            SignatureRelation::NoObserved {
                complete_coverage: false,
                ..
            }
        ),
        "{rel:?}"
    );
}
