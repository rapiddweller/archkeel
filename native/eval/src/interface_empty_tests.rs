// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{CallableData, Declared};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::sections::Section;
use archkeel_facts::{Record, SymbolFact};
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings};
use serde_json::json;

use crate::evidence_scope_tests::{add_whole_scope_gap, base_reply, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

#[derive(Clone, Copy)]
enum EmptyCase {
    CompleteZero,
    UnparsedFile,
    UnreadMacroPublic,
}

fn eval_empty_interface(case: EmptyCase) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("BOUNDARY", "interface_boundary", json!({}))]);
    let internal = node("internal_crate");
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("crates/internal", internal)]).expect("tree");
    let mut reply = base_reply(
        Profile::Rust,
        "crates",
        &[(
            "FILE-lib",
            "crates/internal/src/lib.rs",
            "native.internal",
            "native",
        )],
    );
    match case {
        EmptyCase::CompleteZero => {}
        EmptyCase::UnparsedFile => {
            reply.facts.files.clear();
            reply.facts.coverage.files_parsed = 0;
            add_whole_scope_gap(
                &mut reply,
                "EVD-gap",
                "crates/internal/src/lib.rs",
                "native.internal",
            );
        }
        EmptyCase::UnreadMacroPublic => {
            let mut fn_data = CallableData::declared(
                Declared {
                    module: ModuleName::new("native.internal"),
                    package: PackageName::new("native"),
                    name: "$fn".to_owned(),
                    qualified_name: "native.internal.$fn".to_owned(),
                    parent: None,
                    lexical_parent_id: None,
                    unique: true,
                    visibility: VisibilityDetail {
                        basis: "macro_call".to_owned(),
                        kind: "public".to_owned(),
                        spelling: "gen!".to_owned(),
                    },
                },
                None,
            );
            fn_data.signature_complete = Some(false);
            let rec = Record {
                id: FactId::new("SYM-macro-1"),
                evidence_class: archkeel_facts::vocab::EvidenceClass::Fact,
                area: archkeel_facts::vocab::Area::Source,
                title: "macro pub".to_owned(),
                subjects: vec!["native.internal.$fn".to_owned()],
                evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
                fact_ids: Vec::new(),
                data: SymbolFact::Function(fn_data),
            };
            if let Some(Section::Symbols(list)) = reply
                .facts
                .sections
                .iter_mut()
                .find(|s| matches!(s, Section::Symbols(_)))
            {
                list.push(rec);
            }
        }
    }
    let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Profile::Rust.as_str().to_owned(),
        Vec::new(),
    )
    .with_roots(vec!["crates".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::InterfaceBoundary]),
        Default::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

#[test]
fn empty_public_interface_passes_with_complete_zero_symbols_and_unknown_when_missing_evidence() {
    let pass = eval_empty_interface(EmptyCase::CompleteZero);
    assert_eq!(verdict(&pass, "BOUNDARY"), ("PASS".to_owned(), None));

    let unparsed = eval_empty_interface(EmptyCase::UnparsedFile);
    assert_eq!(verdict(&unparsed, "BOUNDARY").0, "UNKNOWN");

    let unread_macro = eval_empty_interface(EmptyCase::UnreadMacroPublic);
    assert_eq!(verdict(&unread_macro, "BOUNDARY").0, "UNKNOWN");
}
