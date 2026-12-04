// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_snapshot::test_tree::Tree;

use crate::collect::tests::{assembled_facts, provenance, request};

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
    let facts = crate::collect::gather(&request, provenance(), true).0;
    assert!(facts.page_loads.iter().any(|load| matches!(
        &load.target,
        archkeel_facts::page_load::PageLoadTarget::File { path, outside_writes }
            if path == "alias.js" && outside_writes.is_empty()
    )));
    assert!(facts.evidence.iter().any(|evidence| {
        evidence.file == "src/b.js"
            && evidence.excerpt == "shared = 2"
            && facts.gaps.iter().any(|gap| {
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
        let facts = crate::collect::gather(&request, provenance(), true).0;
        assert!(facts.gaps.iter().any(|gap| {
            gap.title == "Runtime dispatch coverage for the assembled context is incomplete"
                && gap.data.data().window_inventory_incomplete
        }));
        let found = facts.evidence.iter().any(|evidence| {
            (evidence.file == "src/alias.js" || evidence.file == "src/b.js")
                && evidence.excerpt == "shared = 2"
                && facts.gaps.iter().any(|gap| {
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
    let facts = crate::collect::gather(&request, provenance(), true).0;
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module"
            && gap
                .data
                .data()
                .runtime_site
                .as_ref()
                .is_some_and(|site| site.path == "src/c.js")
    }));
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Runtime dispatch coverage for the assembled context is incomplete"
            && gap.data.data().window_inventory_incomplete
    }));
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
        let facts = crate::collect::gather(&request, provenance(), true).0;
        if declared {
            assert!(facts.gaps.iter().any(|gap| {
                gap.title == "The declared assembly context is incomplete"
                    && gap.data.data().window_inventory_incomplete
            }));
        }
        let found = facts.evidence.iter().any(|evidence| {
            evidence.file == "src/b.js"
                && evidence.excerpt == "shared = 2"
                && facts.gaps.iter().any(|gap| {
                    gap.title == "Global write in a scanned module"
                        && gap.evidence_ids.contains(&evidence.id)
                })
        });
        assert_eq!(found, separate || !declared, "{manifest_path}");
    }
}

#[test]
fn incomplete_page_keeps_hold_and_only_proven_standalone_writes() {
    let part = "shared = 2;\n";
    let artifact = format!("(function () {{\nlet shared = 0;\n\n{part}}})();\n");
    for (extra, standalone) in [
        ("<template><p>Uncertain</p></template>", false),
        (
            "<template><p>Uncertain</p></template><script src=\"b.js\"></script>",
            true,
        ),
    ] {
        let page = format!("<script>{artifact}</script>{extra}");
        let facts = assembled_facts(
            &page,
            &artifact,
            "assembly.json",
            part,
            "src/index.html",
            true,
        );
        assert!(facts.gaps.iter().any(|gap| {
            gap.title == "The declared assembly context is incomplete"
                && gap.data.data().window_inventory_incomplete
        }));
        let found = facts.evidence.iter().any(|evidence| {
            evidence.file == "src/b.js"
                && evidence.excerpt == "shared = 2"
                && facts.gaps.iter().any(|gap| {
                    gap.title == "Global write in a scanned module"
                        && gap.evidence_ids.contains(&evidence.id)
                })
        });
        assert_eq!(found, standalone, "{extra}");
    }
}

#[test]
fn page_markup_does_not_confuse_script_text_with_an_independent_load() {
    let first = "let historyMode = false;\n";
    let second = "historyMode = true;\nlet oncanvas = 1;\noncanvas = 2;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let manifest = r#"{"artifact":"out.js","prefix":"(function () {\n","separator":"\n","suffix":"})();\n","parts":["src/a.js","src/b.js"]}"#;
    for (extra, standalone, hold) in [
        ("<p>&#183;</p>", false, false),
        (
            "<script type=\"application/json\">{\"oncanvas =\": \"&#183;\"}</script>",
            false,
            true,
        ),
        ("<button onclick=\"load()\">Run</button>", false, true),
        ("<a href=\"javascript:load()\">Run</a>", false, true),
        ("<a href=\"java&#x73;cript:load()\">Run</a>", false, true),
        ("<script src=\"b.js\"></script>", true, false),
        (
            "<script src=\"https://example.invalid/x.js\"></script>",
            false,
            true,
        ),
        ("<script>require('./elk-api.js');</script>", false, true),
        ("<svg><path onload=\"load()\"/></svg>", false, true),
    ] {
        let page = format!("<script>{artifact}</script>{extra}");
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
        let mut request = request(&tree, true);
        request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
            manifest: "assembly.json".to_owned(),
            page: "src/index.html".to_owned(),
        });
        let facts = crate::collect::gather(&request, provenance(), true).0;
        let found = facts.evidence.iter().any(|evidence| {
            evidence.file == "src/b.js"
                && evidence.excerpt == "historyMode = true"
                && facts.gaps.iter().any(|gap| {
                    gap.title == "Global write in a scanned module"
                        && gap.evidence_ids.contains(&evidence.id)
                })
        });
        assert_eq!(found, standalone, "{extra}");
        assert_eq!(
            facts.page_loads.iter().any(|load| matches!(
                &load.target,
                archkeel_facts::page_load::PageLoadTarget::Unresolved(_)
            )),
            hold,
            "{extra}"
        );
    }
}

#[test]
fn report_like_page_keeps_unrelated_gaps_and_observes_inline_bytes() {
    let artifact = "(function () {\nlet shared = 0;\n\nshared = 2;\nwindow.actual = 1;\n})();\n";
    let page = format!(
        "<!doctype html><html><head><title>Report</title><style>body{{color:red}}</style></head>\
         <body><svg><defs><!-- marker --><marker><path d=\"M0 0\"></path></marker></defs>\
         <g><path d=\"M1 1\"/></g></svg><script type=\"application/json\">{{}}</script>\
         <script data-asset=\"view\">{artifact}</script></body></html>"
    );
    let facts = assembled_facts(
        &page,
        artifact,
        "assembly.json",
        "shared = 2;\nwindow.actual = 1;\n",
        "src/index.html",
        true,
    );
    assert!(!facts
        .gaps
        .iter()
        .any(|gap| gap.title == "The declared assembly context is incomplete"));
    let holds = facts
        .page_loads
        .iter()
        .filter(|load| {
            matches!(
                &load.target,
                archkeel_facts::page_load::PageLoadTarget::Unresolved(_)
            )
        })
        .count();
    assert!(holds >= 4);
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module"
            && gap
                .data
                .data()
                .runtime_site
                .as_ref()
                .is_some_and(|site| site.path == "src/b.js")
    }));
}

#[test]
fn separate_source_load_keeps_the_standalone_write() {
    let artifact = "(function () {\nlet shared = 0;\n\nshared = 2;\nwindow.actual = 1;\n})();\n";
    let page = format!("<script>{artifact}</script><script src=\"b.js\"></script>");
    let facts = assembled_facts(
        &page,
        artifact,
        "assembly.json",
        "shared = 2;\nwindow.actual = 1;\n",
        "src/index.html",
        true,
    );
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module"
            && gap.evidence_ids.iter().any(|id| {
                facts.evidence.iter().any(|evidence| {
                    &evidence.id == id
                        && evidence.file == "src/b.js"
                        && evidence.excerpt == "shared = 2"
                })
            })
    }));
}

#[test]
fn a_later_selected_page_keeps_the_standalone_write() {
    let first = "let shared = 0;\n";
    let second = "shared = 2;\nwindow.actual = 1;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let page = format!("<script>{artifact}</script>");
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
        ("src/later.html", "<script src=\"b.js\"></script>"),
    ]);
    let mut request = request(&tree, true);
    request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
        manifest: "assembly.json".to_owned(),
        page: "src/index.html".to_owned(),
    });
    let facts = crate::collect::gather(&request, provenance(), true).0;
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module"
            && gap.evidence_ids.iter().any(|id| {
                facts.evidence.iter().any(|evidence| {
                    &evidence.id == id
                        && evidence.file == "src/b.js"
                        && evidence.excerpt == "shared = 2"
                })
            })
    }));
}

#[cfg(unix)]
#[test]
fn a_separate_alias_load_keeps_the_standalone_write_and_digest() {
    let first = "let shared = 0;\n";
    let second = "shared = 2;\nwindow.actual = 1;\n";
    let artifact = format!("(function () {{\n{first}\n{second}}})();\n");
    let page = format!("<script>{artifact}</script><script src=\"alias.js\"></script>");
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
        "b.js",
        std::path::Path::new(&tree.path()).join("src/alias.js"),
    )
    .unwrap();
    let mut request = request(&tree, true);
    request.resolver.assembly = Some(archkeel_facts::request::TypeScriptAssembly {
        manifest: "assembly.json".to_owned(),
        page: "src/index.html".to_owned(),
    });
    let facts = crate::collect::gather(&request, provenance(), true).0;
    let original = facts
        .inputs
        .iter()
        .find(|input| input.path == "src/b.js")
        .unwrap();
    let alias = facts
        .inputs
        .iter()
        .find(|input| input.path == "src/alias.js")
        .unwrap();
    assert_eq!(original.digest, alias.digest);
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module"
            && gap.evidence_ids.iter().any(|id| {
                facts.evidence.iter().any(|evidence| {
                    &evidence.id == id
                        && evidence.file == "src/b.js"
                        && evidence.excerpt == "shared = 2"
                })
            })
    }));
}

#[test]
fn unsafe_inline_marker_keeps_the_context_incomplete() {
    for part_b in [
        "shared = 2;\n// <!--\n",
        "shared = 2;\nconst text = '</ScRiPt';\n",
    ] {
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
        assert!(facts
            .gaps
            .iter()
            .any(|gap| gap.title == "The declared assembly context is incomplete"));
    }
}

#[test]
fn inline_script_body_is_the_exact_page_byte_range() {
    let page = b"<script\n type='text/javascript'>let x = 1;</script>";
    let scripts = crate::outside_page::script_sources(page);
    assert!(matches!(
        scripts.loaded.as_slice(),
        [(_, crate::outside_page::PageScript::Inline { .. })]
    ));
    if let [(_, crate::outside_page::PageScript::Inline { code, body, .. })] =
        scripts.loaded.as_slice()
    {
        assert_eq!(&page[body.clone()], b"let x = 1;");
        assert_eq!(code, b"\nlet x = 1;");
    }
}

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
