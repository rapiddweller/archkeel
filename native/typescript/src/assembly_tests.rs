// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::collect::tests::assembled_facts;

#[test]
fn computed_constructor_must_not_make_context_complete() {
    let part_b = "shared = 2;\n[][\"filter\"][\"constructor\"](\"globalThis.planted = 1\")();\n";
    let artifact = format!("(function () {{\nlet shared = 0;\n\n{part_b}}})();\n");
    let page = format!("<script>{artifact}</script>");
    let facts = assembled_facts(
        &page,
        &artifact,
        "assembly.json",
        part_b,
        "src/index.html",
        true,
    );
    assert!(!facts
        .gaps
        .iter()
        .any(|gap| gap.title == "Global write in a scanned module"));
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Runtime dispatch coverage for the assembled context is incomplete"
            && gap.data.data().window_inventory_incomplete
    }));
}

#[test]
fn assembly_is_incomplete_when_page_load_facts_are_not_collected() {
    let artifact = "(function () {\nlet shared = 0;\n\nshared = 2;\nwindow.actual = 1;\n})();\n";
    let page = format!("<script>{artifact}</script>");
    let facts = assembled_facts(
        &page,
        artifact,
        "assembly.json",
        "shared = 2;\nwindow.actual = 1;\n",
        "src/index.html",
        false,
    );
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "The declared assembly context is incomplete"
            && gap.data.data().window_inventory_incomplete
    }));
}
