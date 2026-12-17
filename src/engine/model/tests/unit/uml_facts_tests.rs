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
    let settings = Settings::new("shop".to_owned(), profile.as_str().to_owned(), vec![])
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
