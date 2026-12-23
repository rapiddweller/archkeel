// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3013: the run's `ContractDirectories` owns its one Git listing. Each scan without a store
//! lists the work tree once, also with a Code index.

use serde_json::{json, Value};

use super::parts_tests::repo;
use super::tests::{frame, request};

fn listings(asked: &Value) -> usize {
    archkeel_runner::LanguagePrepared::with_prep_counts(|| {
        let before = archkeel_runner::LanguagePrepared::git_listing_count();
        let (found, _) = frame(asked);
        assert_eq!(found["outcome"], "completed", "{found}");
        archkeel_runner::LanguagePrepared::git_listing_count() - before
    })
}

#[test]
fn each_scan_without_a_store_lists_the_work_tree_once() {
    let root = repo("one-listing");
    let mut single = request(&root);
    single["config"] = json!("alpha/src/a/archkeel.toml");
    let mut optional = single.clone();
    optional["config_optional"] = json!(true);
    let mut system = single.clone();
    system["system"] = json!(true);
    // The Code index exists only in Discovery.
    let mut discovery = single.clone();
    discovery["mode"] = json!("discovery");
    let mut indexed = discovery.clone();
    indexed["code_index"] = json!(true);
    let mut indexed_system = indexed.clone();
    indexed_system["system"] = json!(true);
    for (name, asked) in [
        ("single", single),
        ("optional", optional),
        ("system", system),
        ("discovery", discovery),
        ("discovery with a Code index", indexed),
        ("system with a Code index", indexed_system),
    ] {
        assert_eq!(listings(&asked), 1, "{name}");
    }
}
