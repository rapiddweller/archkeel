// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Pair-gap scope across compiler profiles.

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::GapData;
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};
use serde_json::json;

use crate::evidence_scope_tests::base_reply;
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

#[test]
fn mixed_profiles_keep_a_pair_in_its_measured_source() {
    let mut root = node("sys");
    root["rules"] = json!([
        rule(
            "PY",
            "forbidden_dependency",
            json!({"source":"pyapp.a", "target":"pyapp.b", "include_type_checking":true})
        ),
        rule(
            "RUST",
            "forbidden_dependency",
            json!({"source":"native.crate_a", "target":"pyapp.b", "include_type_checking":true})
        )
    ]);
    let bytes = root.to_string().into_bytes();
    let tree = tree(&[("", root), ("py", node("py")), ("rs", node("rs"))]).unwrap();
    let parts = [
        (
            Profile::Python,
            "pyapp",
            "py",
            vec![
                ("A", "py/a.py", "pyapp.a", "pyapp"),
                ("B", "py/b.py", "pyapp.b", "pyapp"),
            ],
        ),
        (
            Profile::Rust,
            "native",
            "rs",
            vec![("R", "rs/lib.rs", "native.crate_a", "native")],
        ),
    ];
    let graphs = parts
        .into_iter()
        .map(|(profile, name, dir, specs)| {
            let mut reply = base_reply(profile, dir, &specs);
            if profile == Profile::Rust {
                let mut data = GapData::at("unread expansion", "");
                data.source_module = Some(ModuleName::new("native.crate_a"));
                let (_, gap) = Record::<GapFact>::unknown_gap(
                    "unread expansion",
                    None,
                    "",
                    GapFact::CollectionGap(data),
                );
                reply.facts.coverage.gaps.push(gap.clone());
                reply.facts.coverage.full_scope = false;
                if let Some(Section::Unknowns(rows)) = reply
                    .facts
                    .sections
                    .iter_mut()
                    .find(|s| matches!(s, Section::Unknowns(_)))
                {
                    rows.push(gap);
                }
            }
            let ingested = archkeel_admission::ingest_typed(reply).unwrap();
            let settings = Settings::new(name.into(), profile.as_str().into(), Vec::new())
                .with_roots(vec![dir.into()])
                .with_producer(Producer::Trusted)
                .with_contract_source(".archkeel.json", &bytes);
            crate::tests::derive_graph(&ingested, settings).unwrap()
        })
        .collect();
    let model = Model::of_directories(tree.comparison(), Graph::join(graphs).unwrap(), None)
        .map_err(|error| error.1)
        .unwrap();
    let out = crate::evaluate(&model, None);
    assert_eq!(verdict(&out, "PY").0, "PASS");
    let (word, reason) = verdict(&out, "RUST");
    assert_eq!(word, "UNKNOWN");
    assert!(matches!(
        reason,
        Some(archkeel_model::Reason::NotComplete(
            archkeel_model::Cause::PairGaps(_)
        ))
    ));
}
