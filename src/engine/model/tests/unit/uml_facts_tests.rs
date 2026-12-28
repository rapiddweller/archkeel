// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::edges::tests::golden;
use crate::{Need, Needs, Producer, Settings, TrojanHorses};
use archkeel_facts::envelope::Profile;

fn uml_facts_for(profile: Profile) -> (Result<bool, String>, Result<(), String>) {
    let mut reply = golden().expect("fixture reply");
    reply.facts.profile = profile;
    reply.facts.adapter.name = profile.as_str().to_owned();
    let ingested = archkeel_admission::ingest_typed(reply).expect("fixture ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(profile.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::UmlTarget]),
        TrojanHorses::default(),
    )
    .expect("graph derives");
    let contract =
        archkeel_contract::testing::tree(&[("", archkeel_contract::testing::node("shop"))])
            .expect("contract")
            .comparison()
            .clone();
    let model = Model::of_directories(&contract, graph, None).expect("model");
    let facts = UmlFacts::of(&model);
    (facts.symbols().map(|_| true), facts.sites())
}

#[test]
fn import_only_profiles_surface_named_symbol_gaps_instead_of_empty_tables() {
    let (symbols, sites) = uml_facts_for(Profile::Dart);
    assert_eq!(
        symbols,
        Err("the dart collector states no symbol facts".to_owned())
    );
    assert_eq!(
        sites,
        Err("the dart collector states no symbol sites".to_owned())
    );
    // TypeScript and Rust state structural symbol facts without symbol site edges.
    for (profile, lang) in [(Profile::TypeScript, "typescript"), (Profile::Rust, "rust")] {
        let (symbols, sites) = uml_facts_for(profile);
        assert_eq!(symbols, Ok(true));
        assert_eq!(
            sites,
            Err(format!("the {lang} collector states no symbol sites"))
        );
    }
    // Positive control: Python still derives a symbol table and symbol sites.
    let (symbols, sites) = uml_facts_for(Profile::Python);
    assert_eq!(symbols, Ok(true));
    assert_eq!(sites, Ok(()));
}

fn single_class_part_reply(
    file_id: &str,
    rel_path: &str,
    package_name: &str,
    module_name: &str,
    class_id: &str,
    attr_id: &str,
) -> archkeel_facts::envelope::Reply {
    use archkeel_facts::envelope::{Input, Role};
    use archkeel_facts::ids::{FactId, ModuleName, PackageName};
    use archkeel_facts::{Section, SymbolFact};

    let mut reply = golden().expect("fixture reply");
    let facts = &mut reply.facts;
    facts.profile = Profile::TypeScript;
    facts.adapter.name = Profile::TypeScript.as_str().to_owned();
    facts.coverage.selected_files = vec![rel_path.to_owned()];
    facts.coverage.files_read = 1;
    facts.coverage.files_parsed = 1;
    facts.coverage.full_scope = true;
    facts.coverage.gaps.clear();
    facts.inputs = vec![Input {
        path: rel_path.to_owned(),
        digest: "a".repeat(64),
        role: Role::Selected,
    }];
    let mut file = facts.files[0].clone();
    file.id = FactId::new(file_id);
    file.rel_path = rel_path.to_owned();
    file.package = PackageName::new(package_name);
    file.module = ModuleName::new(module_name);
    let ev_id = file.evidence_id.clone();
    facts.files = vec![file];
    facts.owned_files.clear();
    facts.imports.clear();
    facts.source_call_candidates.clear();
    facts.evidence.retain(|ev| ev.id == ev_id);
    facts.evidence[0].file = rel_path.to_owned();

    let mut class_record = facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(records) => records
                .iter()
                .find(|row| matches!(row.payload(), SymbolFact::Class(d) if !d.attribute_declarations.is_empty()))
                .cloned(),
            _ => None,
        })
        .expect("fixture class with attribute");
    class_record.id = FactId::new(class_id);
    class_record.subjects = vec![module_name.to_owned()];
    class_record.evidence_ids = vec![ev_id.clone()];
    if let SymbolFact::Class(ref mut data) = class_record.data {
        data.package = PackageName::new(package_name);
        data.module = ModuleName::new(module_name);
        data.qualified_name = format!("{module_name}.Order");
        data.name = "Order".to_owned();
        data.parent = None;
        data.lexical_parent_id = None;
        data.base_declarations.clear();
        let mut attr = data.attribute_declarations[0].clone();
        attr.definition_id = FactId::new(attr_id);
        attr.evidence_ids = vec![ev_id];
        data.attribute_declarations = vec![attr];
        for inv in &mut data.member_inventories {
            inv.definition_ids = match inv.kind {
                archkeel_facts::vocab::MemberKind::Attribute => vec![FactId::new(attr_id)],
                archkeel_facts::vocab::MemberKind::Method => Vec::new(),
            };
        }
    }

    for section in &mut facts.sections {
        match section {
            Section::Symbols(records) => *records = vec![class_record.clone()],
            Section::Imports(records) => records.clear(),
            Section::Calls(records) => records.clear(),
            Section::References(records) => records.clear(),
            Section::Bindings(records) => records.clear(),
            Section::Constructs(records) => records.clear(),
            Section::Unknowns(records) => records.clear(),
            Section::TypingSignals(records) => records.clear(),
        }
    }
    reply
}

#[test]
fn cross_part_duplicate_attribute_id_is_refused_before_eval() {
    let shared_attr_id = "TSATTR-cross-part-shared";
    let reply_one = single_class_part_reply(
        "FILE-part-one",
        "src/part_one/order.ts",
        "shop.src.part_one",
        "shop.src.part_one.order_x2e_ts",
        "TSDEF-part-one-order",
        shared_attr_id,
    );
    let reply_two = single_class_part_reply(
        "FILE-part-two",
        "src/part_two/order.ts",
        "shop.src.part_two",
        "shop.src.part_two.order_x2e_ts",
        "TSDEF-part-two-order",
        shared_attr_id,
    );
    let ingested_one = archkeel_admission::ingest_typed(reply_one).expect("part one ingests");
    let ingested_two = archkeel_admission::ingest_typed(reply_two).expect("part two ingests");

    let needs = Needs::from_reasons([Need::UmlTarget, Need::SignatureConformity]);
    let settings_one = Settings::new(
        "shop".to_owned(),
        Some(Profile::TypeScript.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);
    let settings_two = Settings::new(
        "shop".to_owned(),
        Some(Profile::TypeScript.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted);

    let graph_one = Graph::derive_for(&ingested_one, settings_one, &needs, TrojanHorses::default())
        .expect("part one derives");
    let graph_two = Graph::derive_for(&ingested_two, settings_two, &needs, TrojanHorses::default())
        .expect("part two derives");

    let joined = Graph::join(vec![graph_one, graph_two]).expect("distinct modules join");
    let contract =
        archkeel_contract::testing::tree(&[("", archkeel_contract::testing::node("shop"))])
            .expect("contract")
            .comparison()
            .clone();
    let model = Model::of_directories(&contract, joined, None).expect("model");

    assert!(model.profile_symbols(model.graph()).is_err());
    assert!(matches!(
        model.declaration_symbols("shop.src.part_one.order_x2e_ts:Order"),
        Some(Err(crate::MissingSymbols::Refused(_)))
    ));
    let err = UmlFacts::of(&model)
        .symbols()
        .expect_err("broken joined symbol table must not reach eval");
    assert!(
        err.contains("duplicate symbol id across parts: TSATTR-cross-part-shared"),
        "{err}"
    );
    assert_eq!(
        model
            .graph()
            .raw_symbols()
            .expect("joined table")
            .entities()
            .iter()
            .filter(|entity| entity.id == shared_attr_id)
            .count(),
        1
    );
}
