// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn work_tree_and_producer_holds_survive_together() {
    let contract = crate::tests::contract(|_| {}).unwrap();
    let reply = crate::tests::reply(|reply| {
        reply["facts"]["source"]["git_head"] = serde_json::json!("unknown");
    })
    .unwrap();
    let settings = crate::gap_scope_tests::rooted().with_producer(Producer::External);
    let model = crate::tests::derive_model(&contract, &reply, settings).unwrap();
    let scope = Scope::of(&model);
    assert!(
        scope.holds.contains(&Cause::WorkTree.into()),
        "{:?}",
        scope.holds
    );
    assert!(
        scope.holds.contains(&Cause::Producer.into()),
        "{:?}",
        scope.holds
    );
}
