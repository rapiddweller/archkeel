// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn system_reviews_require_the_same_linked_checkout_and_contract_for_each_part() {
    let root = super::super::tests::repository("review-snapshot");
    let identity = archkeel_runner::Identity {
        root: root.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let scan = archkeel_runner::LanguagePrepared::prepare(
        &identity,
        &archkeel_runner::ContractFiles::directory(&identity, 1 << 26, None).unwrap(),
        None,
        None,
        false,
    )
    .unwrap()
    .collect(None, false)
    .unwrap();
    let snapshot = scan.request.source.clone();
    let files = std::collections::BTreeMap::from([(".archkeel.json".to_owned(), "a".repeat(64))]);
    let trust = dual_run::linked_trust(
        scan.collector(),
        Arc::default(),
        scan.namespace.clone(),
        Some(&scan.reply),
    );
    let mut part = dual_run::ExtraPart {
        id: "part".to_owned(),
        namespace: scan.namespace,
        trust,
        roots: scan.roots,
        snapshot: snapshot.clone(),
        entry_points: None,
        reply: scan.reply,
        collect: dual_run::Collect::Derived {
            request: scan.request,
            contract_files: files.clone(),
            target: None,
        },
    };
    assert!(shares_checkout(&snapshot, &part, &files));
    assert!(!shares_checkout(&snapshot, &part, &Default::default()));
    let mut other = snapshot.clone();
    other.root.push_str("/other");
    assert!(!shares_checkout(&other, &part, &files));
    let dual_run::Collect::Derived { request, .. } = &mut part.collect;
    request.source.git_head = "b".repeat(40);
    assert!(!shares_checkout(&snapshot, &part, &files));
    let dual_run::Collect::Derived { request, .. } = &mut part.collect;
    request.source = snapshot.clone();
    assert!(shares_checkout(&snapshot, &part, &files));
    part.trust.settings = part
        .trust
        .settings
        .with_producer(archkeel_model::Producer::External);
    assert!(!shares_checkout(&snapshot, &part, &files));
}
