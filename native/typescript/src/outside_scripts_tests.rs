// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the window of a script outside the scan roots (AD-2390). Each such file that can
// write a global is one window, whatever scanned code reads. A test file, a declaration, an
// installed package and a hidden directory are not read.

use archkeel_snapshot::test_tree::Tree;

use crate::collect::collect;
use crate::collect::tests::{provenance, request};

/// The files that the windows of a tree name, sorted.
fn windows(outside: &[(&str, &str)]) -> Vec<String> {
    let mut files = vec![
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export const a = 1;\n"),
    ];
    files.extend_from_slice(outside);
    let tree = Tree::new(&files);
    let facts = collect(&request(&tree, true), provenance());
    let mut found: Vec<_> = facts
        .gaps
        .iter()
        .filter(|gap| gap.title.contains("outside the scan roots"))
        .filter_map(|gap| gap.data.data().file.clone())
        .collect();
    found.sort();
    found
}

#[test]
fn a_script_that_writes_a_global_is_one_window_for_all_its_writes() {
    let code = "window.open = one;\nglobalThis.Math = two;\ndocument = three;\n";
    assert_eq!(windows(&[("boot.js", code)]), ["boot.js"]);
}

#[test]
fn each_writer_file_is_its_own_window() {
    let writer = "window.open = 1;\n";
    assert_eq!(
        windows(&[("one.js", writer), ("two.js", writer)]),
        ["one.js", "two.js"]
    );
}

#[test]
fn a_classic_script_with_a_top_level_binding_is_a_window() {
    assert_eq!(windows(&[("lib.js", "function helper() {}\n")]), ["lib.js"]);
    assert_eq!(windows(&[("lib.js", "var shared = 1;\n")]), ["lib.js"]);
}

#[test]
fn a_module_without_a_global_write_is_no_window() {
    let module = "export function helper() {}\nconst local = 1;\n";
    assert!(windows(&[("lib.js", module)]).is_empty());
    // A member write of a global patches it, so it is a window (no reader is resolved).
    assert_eq!(
        windows(&[("tools/env.js", "document.title = 'x';\n")]),
        ["tools/env.js"]
    );
}

#[test]
fn an_inline_page_script_is_a_window_and_a_template_is_none() {
    let page = "<html><body>\n<script>\nwindow.open = () => 1;\n</script></body></html>\n";
    assert_eq!(windows(&[("index.html", page)]), ["index.html"]);
    let quiet =
        "<script src=\"app.js\"></script>\n<script type=\"text/template\">open = 1</script>\n";
    assert!(windows(&[("page.html", quiet)]).is_empty());
}

#[test]
fn attributes_with_similar_names_do_not_hide_inline_javascript() {
    for attributes in [
        r#"data-src="x""#,
        r#"data-type="text/template""#,
        r#"title="src > type""#,
        r#"data-src="x" type="module""#,
    ] {
        let page = format!("<script {attributes}>globalThis.Math = 1;</script>");
        assert_eq!(
            windows(&[("page.html", &page)]),
            ["page.html"],
            "{attributes}"
        );
    }
    assert!(windows(&[(
        "page.html",
        r#"<script src="x" data-src="y">globalThis.Math = 1;</script>"#
    )])
    .is_empty());
}

#[test]
fn a_script_that_cannot_be_parsed_is_a_coverage_gap() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export const a = 1;\n"),
        ("broken.js", "function broken(\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let gap = facts
        .gaps
        .iter()
        .find(|gap| gap.title.contains("cannot be parsed"))
        .unwrap();
    assert!(!gap.data.data().runtime_hazard);
    assert!(matches!(
        gap.data,
        archkeel_facts::GapFact::CollectionGap(_)
    ));
    assert!(windows(&[("broken.js", "function broken(\n")]).is_empty());
}

#[test]
fn an_unparseable_inline_script_does_not_hide_an_observed_writer() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export const a = 1;\n"),
        (
            "page.html",
            "<script>function broken(</script><script>window.x = 1;</script>",
        ),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(facts
        .gaps
        .iter()
        .any(|gap| gap.title.contains("cannot be parsed")));
    assert!(facts.gaps.iter().any(|gap| gap.data.data().runtime_hazard));
}

#[test]
fn a_test_file_a_declaration_and_a_hidden_directory_are_read_as_the_rules_say() {
    let writer = "window.open = 1;\n";
    assert!(windows(&[("boot.test.js", writer)]).is_empty());
    assert!(windows(&[("types.d.ts", writer)]).is_empty());
    assert!(windows(&[("node_modules/pkg/index.js", writer)]).is_empty());
    assert_eq!(
        windows(&[(".storybook/preview.js", writer)]),
        [".storybook/preview.js"]
    );
}

#[test]
fn the_window_cites_the_script_at_its_first_write() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export const a = 1;\n"),
        ("boot.js", "\n\nwindow.open = 2;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let window = facts
        .gaps
        .iter()
        .find(|gap| gap.data.data().file.as_deref() == Some("boot.js"))
        .unwrap();
    assert_eq!(window.data.data().line, Some(3));
    assert!(window.data.data().runtime_hazard);
}

#[test]
fn scanned_global_writes_are_windows_but_reads_are_not() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        (
            "src/a.ts",
            "export const href = window.location.href;\nglobalThis.shared = 1;\n",
        ),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module" && gap.data.data().runtime_hazard
    }));
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "global access not decided" && !gap.data.data().runtime_hazard
    }));
}

#[test]
fn a_module_without_global_references_has_no_global_gap() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export const value = 1;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(!facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module" || gap.title == "global access not decided"
    }));
}

#[test]
fn a_global_read_on_the_right_of_a_write_stays_undecided() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export {}; window.value = globalThis.other;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert_eq!(
        facts
            .gaps
            .iter()
            .filter(|gap| gap.title == "global access not decided")
            .count(),
        1
    );
}
