// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: Explore with a 9.0.0 request (AD-313). A scope that holds only test sources must not
// read as a complete scan of zero files.

use archkeel_facts::envelope::{Dirty, Profile};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Scope, SourceInput, TypeScriptSettings};

use super::*;
use archkeel_source::test_tree::Tree;

pub(crate) fn request(tree: &Tree, exclude_test_sources: bool) -> TypeScriptRequest {
    TypeScriptRequest {
        protocol_version: Version::V18,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["src".to_owned()],
            namespace: "shop".to_owned(),
            exclude_test_sources: Some(exclude_test_sources),
        },
        resolver: TypeScriptSettings {
            test_sources: None,
            tsconfig: "tsconfig.json".to_owned(),
            bundler: false,
            assembly: None,
        },
    }
}

pub(crate) fn provenance() -> Provenance {
    Provenance::native(
        Profile::TypeScript,
        ("0+unknown", &"0".repeat(64)),
        ("1.88.0", "1.88"),
    )
}

pub(crate) fn reply(
    request: &TypeScriptRequest,
) -> Result<archkeel_facts::envelope::Reply, String> {
    crate::typed_reply(
        request,
        provenance(),
        Version::V18,
        crate::Mode::Verification,
        archkeel_source::ReadScope::Whole,
    )
    .map_err(|why| why.to_string())
}

#[test]
fn a_scope_of_only_test_sources_is_not_complete() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.test.ts", ""),
        ("src/tests/b.ts", ""),
    ]);
    let error = reply(&request(&tree, true)).unwrap_err();
    assert!(error.contains("No production source"), "{error}");
    let kept = reply(&request(&tree, false)).unwrap().facts;
    assert_eq!(
        kept.coverage.selected_files,
        ["src/a.test.ts", "src/tests/b.ts"]
    );
    assert!(kept.coverage.gaps.is_empty());
}

#[test]
fn linked_reply_names_excluded_tests_and_keeps_production_names() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/latest.ts", ""),
        ("src/a.test.ts", ""),
        ("src/tests/helper.ts", ""),
    ]);
    let reply = reply(&request(&tree, true)).unwrap();
    assert_eq!(
        reply
            .facts
            .excluded_sources
            .iter()
            .map(|file| {
                (
                    file.path.as_str(),
                    file.module.as_ref().map(|name| name.as_str()),
                )
            })
            .collect::<Vec<_>>(),
        [
            ("src/a.test.ts", Some("shop.src.a_x2e_test_x2e_ts")),
            ("src/tests/helper.ts", Some("shop.src.tests.helper_x2e_ts")),
        ]
    );
    assert_eq!(reply.facts.coverage.selected_files, ["src/latest.ts"]);
}

#[test]
fn an_oversized_input_refuses_the_whole_program() {
    let huge = "x".repeat(archkeel_source::MAX_FILE_BYTES as usize + 1);
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", ""),
        ("src/huge.ts", &huge),
    ]);
    let error = reply(&request(&tree, false)).unwrap_err();
    assert!(
        error.contains("size limit") && error.contains("src/huge.ts"),
        "{error}"
    );
}

pub(crate) fn assembled_facts(
    page: &str,
    artifact: &str,
    manifest_path: &str,
    part_b: &str,
    page_path: &str,
) -> archkeel_facts::envelope::Facts {
    let manifest = r#"{"artifact":"out.js","prefix":"(function () {\n","separator":"\n","suffix":"})();\n","parts":["src/a.js","src/b.js"]}"#;
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"allowJs":true},"files":["src/a.js","src/b.js"]}"#,
        ),
        ("assembly.json", manifest),
        ("src/a.js", "let shared = 0;\n"),
        ("src/b.js", part_b),
        ("out.js", artifact),
        ("src/index.html", page),
    ]);
    let mut request = request(&tree, true);
    request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
        manifest: manifest_path.to_owned(),
        page: page_path.to_owned(),
    });
    reply(&request).unwrap().facts
}

#[test]
fn selected_page_assembly_keeps_fragment_evidence_and_real_global_write() {
    let artifact = "(function () {\nlet shared = 0;\n\nshared = 2;\nwindow.actual = 1;\n})();\n";
    let page = format!("<script>{artifact}</script>");
    let facts = assembled_facts(
        &page,
        artifact,
        "assembly.json",
        "shared = 2;\nwindow.actual = 1;\n",
        "src/index.html",
    );
    assert!(
        !facts
            .coverage
            .gaps
            .iter()
            .any(|gap| gap.title == "The declared assembly context is incomplete")
    );
    assert!(facts.coverage.gaps.iter().any(|gap| {
        gap.title == "Runtime dispatch coverage for the assembled context is incomplete"
            && gap.payload().data().window_inventory_incomplete
    }));
    assert!(
        facts
            .page_loads
            .as_ref()
            .unwrap()
            .iter()
            .any(|load| match &load.target {
                archkeel_facts::page_load::PageLoadTarget::Inline { writes } => {
                    load.page == "src/index.html" && writes.iter().any(|write| write.site.is_some())
                }
                _ => false,
            })
    );
    let writes: Vec<_> = facts
        .coverage
        .gaps
        .iter()
        .filter(|gap| gap.title == "Global write in a scanned module")
        .collect();
    assert_eq!(writes.len(), 1);
    let site = writes[0].payload().data().runtime_site.as_ref().unwrap();
    assert_eq!(site.path, "src/b.js");
    assert!(writes[0].evidence_ids.iter().any(|id| {
        facts
            .evidence
            .iter()
            .any(|evidence| &evidence.id == id && evidence.file == "src/b.js" && evidence.line == 2)
    }));
}

#[test]
fn missing_ambiguous_stale_or_opaque_context_is_incomplete() {
    let artifact = "(function () {\nlet shared = 0;\n\nshared = 2;\nwindow.actual = 1;\n})();\n";
    for (page, output, manifest, selected_page) in [
        (
            format!("<script>{artifact}</script>"),
            artifact,
            "missing.json",
            "src/index.html",
        ),
        (
            format!("<script>{artifact}</script>"),
            artifact,
            "assembly.json",
            "src/missing.html",
        ),
        (
            "<p>no script</p>".to_owned(),
            artifact,
            "assembly.json",
            "src/index.html",
        ),
        (
            format!("<script>{artifact}</script><script>{artifact}</script>"),
            artifact,
            "assembly.json",
            "src/index.html",
        ),
        (
            format!("<script>{artifact}</script>"),
            "stale",
            "assembly.json",
            "src/index.html",
        ),
        (
            format!("<script>{artifact}</script><template></template>"),
            artifact,
            "assembly.json",
            "src/index.html",
        ),
    ] {
        let facts = assembled_facts(
            &page,
            output,
            manifest,
            "shared = 2;\nwindow.actual = 1;\n",
            selected_page,
        );
        assert!(
            facts
                .coverage
                .gaps
                .iter()
                .any(|gap| gap.title == "The declared assembly context is incomplete")
        );
    }
}

#[test]
fn the_index_does_not_observe_ignored_code_or_script_hosts() {
    let tree = Tree::new(&[
        ("src/visible.ts", "export const entry = 1;"),
        ("src/built.js", "alert(1);"),
        ("src/report.html", "<script>unknown()</script>"),
    ]);
    let listed = std::sync::Arc::new(["src/visible.ts".to_owned()].into());
    let scope = archkeel_source::ReadScope::Inventory(listed);
    let mut source_tree = SourceTree::scoped(&tree.path(), scope);
    let paths = super::Inventory::discover(
        &mut source_tree,
        &request(&tree, false),
        &["src".to_owned()],
    );
    assert!(paths.pages.is_empty());
    assert_eq!(
        paths.code.into_iter().collect::<Vec<_>>(),
        ["src/visible.ts"]
    );
}

#[test]
fn changed_input_is_refused_before_any_facts_are_admitted() {
    let tree = archkeel_source::test_tree::Tree::new(&[("src/a.ts", "export const x=1;")]);
    let mut source_tree = SourceTree::new(&tree.path());
    source_tree.read("src/a.ts").unwrap();
    let measured = Measured {
        path: "src/a.ts".to_owned(),
        sha256: "0".repeat(64),
    };
    assert_eq!(
        verify(&mut source_tree, &mut HashMap::new(), vec![measured]).unwrap_err(),
        "input_changed: src/a.ts"
    );
}

#[test]
fn an_imported_file_is_bounded_before_publication() {
    let source = " ".repeat(5 << 20);
    let tree = Tree::new(&[
        ("tsconfig.json", r#"{"files":["src/api.ts"]}"#),
        ("src/api.ts", "import './large';"),
        ("src/large.ts", &source),
    ]);
    let error = reply(&request(&tree, false)).unwrap_err();
    assert!(
        error.contains("over the size limit") && error.contains("src/large.ts"),
        "{error}"
    );
}

#[test]
fn place_keeps_utf16_column_and_utf8_anchor_byte_on_multibyte_line() {
    // 450 non-BMP emoji = 450 chars = 900 UTF-16 units = 1,800 UTF-8 bytes, placing the target
    // past char 465 (beyond the 400-char diagnostic window from byte 0 or UTF-16 column).
    let prefix = format!("const emoji = '{}'; ", "😀".repeat(450));
    let line = format!("{prefix}import './missing';\n");
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("src/a.ts", &line)]);
    let facts = reply(&request(&tree, false)).unwrap().facts;
    let gap = facts
        .coverage
        .gaps
        .iter()
        .find(|g| g.title.contains("missing"))
        .expect("missing import gap");
    let ev = facts
        .evidence
        .iter()
        .find(|e| gap.evidence_ids.contains(&e.id))
        .expect("gap evidence");
    assert!(ev.excerpt.contains("./missing"), "excerpt: {}", ev.excerpt);
    assert!(ev.excerpt.chars().count() <= 400);
    assert!(ev.column > 900, "column: {}", ev.column);
    // An intentionally wrong anchor (byte 0) must miss the target beyond the first 400 chars.
    let wrong_zero = archkeel_facts::envelope::Evidence::diagnostic(
        "src/a.ts",
        1,
        1,
        ev.column,
        line.trim_end(),
        0,
    );
    assert!(
        !wrong_zero.excerpt.contains("./missing"),
        "byte-0 anchor unexpectedly contained target: {}",
        wrong_zero.excerpt
    );
    // Confusing the UTF-16 column with a UTF-8 byte offset must also miss the target.
    let wrong_utf16 = archkeel_facts::envelope::Evidence::diagnostic(
        "src/a.ts",
        1,
        1,
        ev.column,
        line.trim_end(),
        usize::try_from(ev.column).unwrap(),
    );
    assert!(
        !wrong_utf16.excerpt.contains("./missing"),
        "utf16-as-byte anchor unexpectedly contained target: {}",
        wrong_utf16.excerpt
    );
}
