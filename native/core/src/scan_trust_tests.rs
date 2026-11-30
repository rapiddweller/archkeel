// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the identity of a reply from the collector that runs in the core.

use archkeel_store::Ingested;
use serde_json::{json, Value};

use super::super::{in_process, CODE_DIGEST, PRODUCER_NOT_VERIFIED};

fn ingested(change: impl FnOnce(&mut Value)) -> Ingested {
    let reply = crate::engine::tests::golden_reply_with(change);
    archkeel_store::ingest_reply(&reply, 1 << 30).ok().unwrap()
}

fn ours(value: &mut Value) {
    value["facts"]["adapter"]["code_digest"] = json!(CODE_DIGEST);
}

#[test]
fn the_in_process_trust_needs_the_profile_the_adapter_and_the_digest_of_this_build() {
    let trust = |profile, reply: &Ingested| {
        in_process(profile, Default::default(), Default::default())("shop".to_owned(), Some(reply))
    };
    assert_eq!(
        trust("archkeel-typescript-imports", &ingested(ours)).gap,
        None
    );
    let refused = [
        trust("archkeel-typescript-imports", &ingested(|_| {})),
        trust("archkeel-rust-imports", &ingested(ours)),
        trust(
            "archkeel-typescript-imports",
            &ingested(|value| {
                ours(value);
                value["facts"]["adapter"]["name"] = json!("archkeel-rust-imports");
            }),
        ),
    ];
    for trust in refused {
        let gap = trust.gap.unwrap_or_default();
        assert!(gap.starts_with(PRODUCER_NOT_VERIFIED), "{gap}");
    }
}

/// AD-406 review F2: a reply of another profile that names the adapter of the profile that ran
/// and the code digest of this build. The store accepts it (it holds the registered Rust set), so
/// the profile compare of `in_process` is the only check that refuses it.
#[test]
fn the_in_process_trust_refuses_a_reply_of_another_profile_with_the_adapter_of_this_one() {
    let foreign = ingested(|value| {
        ours(value);
        value["facts"]["profile"] = json!("archkeel-rust-imports");
        // The table of the Rust collector registers this set (AD-688).
        value["facts"]["validation"]["registered"] = json!([{
            "sections": ["imports", "unknowns", "symbols"], "optional_sections": [],
            "features": ["rust-crate-edges"], "optional_features": [], "constructs": []}]);
        value["facts"]["capabilities"]["resolution_features"] = json!(["rust-crate-edges"]);
        value["facts"]["capabilities"]["constructs"] = json!([]);
        let kept = ["imports", "symbols", "unknowns"];
        let facts = &mut value["facts"];
        if let Some(sections) = facts["sections"].as_array_mut() {
            sections.retain(|section| kept.iter().any(|name| section["name"] == *name));
            sections
                .iter_mut()
                .filter_map(|section| section["records"].as_array_mut())
                .flatten()
                .for_each(|record| record["fact_ids"] = json!([]));
        }
        facts["capabilities"]["sections"] = json!(kept);
    });
    assert_eq!(
        foreign.reply().facts.adapter.name,
        "archkeel-typescript-imports"
    );
    let gap = in_process(
        "archkeel-typescript-imports",
        Default::default(),
        Default::default(),
    )("shop".to_owned(), Some(&foreign))
    .gap;
    assert!(gap.is_some_and(|gap| gap.starts_with(PRODUCER_NOT_VERIFIED)));
}
