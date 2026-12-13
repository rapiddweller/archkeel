// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::collect::tests::{assembled_facts, reply, request};
use archkeel_snapshot::test_tree::Tree;

#[test]
fn matching_page_and_artifact_still_require_the_exact_manifest_bytes() {
    let second = "shared = 2;\n";
    let good = format!("(function () {{\nlet shared = 0;\n\n{second}}})();\n");
    for artifact in [
        good.replacen("(function", " (function", 1),
        good.replace("\n\n", "\n"),
        good.replace("shared = 2", "shared = 3"),
        good.trim_end().to_owned(),
        format!("{good} "),
    ] {
        let page = format!("<script>{artifact}</script>");
        let facts = assembled_facts(&page, &artifact, "assembly.json", second, "src/index.html");
        assert!(
            facts.coverage.gaps.iter().any(|gap| {
                gap.title == "The declared assembly context is incomplete"
                    && gap.payload().data().window_inventory_incomplete
            }),
            "{artifact}"
        );
    }
}

#[test]
fn unavailable_assembly_does_not_invent_standalone_writes() {
    let first = "let shared = 0;\n";
    let second = "shared = 2;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let manifest = r#"{"artifact":"out.js","prefix":"(function () {\n","separator":"\n","suffix":"})();\n","parts":["src/a.js","src/b.js"]}"#;
    for (output, manifest_path, declared, separate) in [
        (Some("stale"), "assembly.json", true, false),
        (None, "assembly.json", true, false),
        (Some(artifact.as_str()), "missing.json", true, false),
        (Some("stale"), "assembly.json", true, true),
        (None, "assembly.json", true, true),
        (Some(artifact.as_str()), "missing.json", true, true),
        (Some(artifact.as_str()), "assembly.json", false, false),
    ] {
        let page = format!(
            "<script>{artifact}</script>{}",
            if separate {
                "<script src=\"b.js\"></script>"
            } else {
                ""
            }
        );
        let mut files = vec![
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"allowJs":true},"files":["src/a.js","src/b.js"]}"#,
            ),
            ("assembly.json", manifest),
            ("src/a.js", first),
            ("src/b.js", second),
            ("src/index.html", page.as_str()),
        ];
        if let Some(output) = output {
            files.push(("out.js", output));
        }
        let tree = Tree::new(&files);
        let mut request = request(&tree, true);
        if declared {
            request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
                manifest: manifest_path.to_owned(),
                page: "src/index.html".to_owned(),
            });
        }
        let facts = reply(&request).unwrap().facts;
        if declared {
            assert!(facts.coverage.gaps.iter().any(|gap| {
                gap.title == "The declared assembly context is incomplete"
                    && gap.payload().data().window_inventory_incomplete
            }));
        }
        let found = facts.evidence.iter().any(|evidence| {
            evidence.file == "src/b.js"
                && evidence.excerpt == "shared = 2"
                && facts.coverage.gaps.iter().any(|gap| {
                    gap.title == "Global write in a scanned module"
                        && gap.evidence_ids.contains(&evidence.id)
                })
        });
        assert_eq!(found, separate || !declared, "{manifest_path}");
    }
}

#[cfg(unix)]
#[test]
fn parent_alias_of_fragment_is_not_an_outside_script() {
    let first = "let shared = 0;\n";
    let second = "shared = 2;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let page = format!("<script>{artifact}</script><script src=\"../alias.js\"></script>");
    let manifest = r#"{"artifact":"out.js","prefix":"(function () {\n","separator":"\n","suffix":"})();\n","parts":["src/a.js","src/b.js"]}"#;
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"allowJs":true},"files":["src/a.js","src/b.js"]}"#,
        ),
        ("assembly.json", manifest),
        ("src/a.js", first),
        ("src/b.js", second),
        ("out.js", &artifact),
        ("src/index.html", &page),
    ]);
    std::os::unix::fs::symlink(
        "src/b.js",
        std::path::Path::new(&tree.path()).join("alias.js"),
    )
    .unwrap();
    let mut request = request(&tree, true);
    request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
        manifest: "assembly.json".to_owned(),
        page: "src/index.html".to_owned(),
    });
    let facts = reply(&request).unwrap().facts;
    assert!(
        facts
            .page_loads
            .as_ref()
            .unwrap()
            .iter()
            .any(|load| matches!(
                &load.target,
                archkeel_facts::page_load::PageLoadTarget::File { path, outside_writes }
                    if path == "alias.js" && outside_writes.is_empty()
            ))
    );
    assert!(facts.evidence.iter().any(|evidence| {
        evidence.file == "src/b.js"
            && evidence.excerpt == "shared = 2"
            && facts.coverage.gaps.iter().any(|gap| {
                gap.title == "Global write in a scanned module"
                    && gap.evidence_ids.contains(&evidence.id)
            })
    }));
}

#[cfg(unix)]
#[test]
fn selected_fragment_alias_needs_a_separate_load_for_standalone_writes() {
    let first = "let shared = 0;\n";
    let second = "shared = 2;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let manifest = r#"{"artifact":"out.js","prefix":"(function () {\n","separator":"\n","suffix":"})();\n","parts":["src/a.js","src/b.js"]}"#;
    for separate in [false, true] {
        let page = format!(
            "<script>{artifact}</script>{}",
            if separate {
                "<script src=\"alias.js\"></script>"
            } else {
                ""
            }
        );
        let tree = Tree::new(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"allowJs":true},"files":["src/a.js","src/b.js","src/alias.js"]}"#,
            ),
            ("assembly.json", manifest),
            ("src/a.js", first),
            ("src/b.js", second),
            ("out.js", &artifact),
            ("src/index.html", &page),
        ]);
        std::os::unix::fs::symlink(
            "b.js",
            std::path::Path::new(&tree.path()).join("src/alias.js"),
        )
        .unwrap();
        let mut request = request(&tree, true);
        request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
            manifest: "assembly.json".to_owned(),
            page: "src/index.html".to_owned(),
        });
        let facts = reply(&request).unwrap().facts;
        assert!(facts.coverage.gaps.iter().any(|gap| {
            gap.title == "Runtime dispatch coverage for the assembled context is incomplete"
                && gap.payload().data().window_inventory_incomplete
        }));
        let found = facts.evidence.iter().any(|evidence| {
            (evidence.file == "src/alias.js" || evidence.file == "src/b.js")
                && evidence.excerpt == "shared = 2"
                && facts.coverage.gaps.iter().any(|gap| {
                    gap.title == "Global write in a scanned module"
                        && gap.evidence_ids.contains(&evidence.id)
                })
        });
        assert_eq!(found, separate);
    }
}

#[test]
fn complete_assembly_keeps_global_write_in_selected_non_fragment() {
    let first = "let shared = 0;\n";
    let second = "shared = 2;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let page = format!("<script>{artifact}</script>");
    let manifest = r#"{"artifact":"out.js","prefix":"(function () {\n","separator":"\n","suffix":"})();\n","parts":["src/a.js","src/b.js"]}"#;
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"allowJs":true},"files":["src/a.js","src/b.js","src/c.js"]}"#,
        ),
        ("assembly.json", manifest),
        ("src/a.js", first),
        ("src/b.js", second),
        ("src/c.js", "window.actual = 1;\n"),
        ("out.js", &artifact),
        ("src/index.html", &page),
    ]);
    let mut request = request(&tree, true);
    request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
        manifest: "assembly.json".to_owned(),
        page: "src/index.html".to_owned(),
    });
    let facts = reply(&request).unwrap().facts;
    assert!(facts.coverage.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module"
            && gap
                .data
                .data()
                .runtime_site
                .as_ref()
                .is_some_and(|site| site.path == "src/c.js")
    }));
    assert!(facts.coverage.gaps.iter().any(|gap| {
        gap.title == "Runtime dispatch coverage for the assembled context is incomplete"
            && gap.payload().data().window_inventory_incomplete
    }));
}
