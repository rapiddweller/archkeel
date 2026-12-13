// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use archkeel_snapshot::test_tree::Tree;
use tsrs_core::{CompilerOptions, ModuleResolutionKind, ScriptTarget};

#[test]
fn removed_node10_setting_is_not_equivalent_to_default_resolution() {
    // Suppressing TS5108 would silently substitute a different resolver for Zod.
    let options = CompilerOptions {
        target: ScriptTarget::ES2018,
        module_resolution: ModuleResolutionKind::NODE10,
        ..Default::default()
    };
    assert_eq!(
        options.get_module_resolution_kind(),
        ModuleResolutionKind::BUNDLER
    );
}

#[test]
fn oversize_refused_before_configuration_or_compiler() {
    let project = Tree::new(&[("src/oversize.ts", "")]);
    std::fs::File::create(project.root.join("src/oversize.ts"))
        .unwrap()
        .set_len(400 * 1024 * 1024)
        .unwrap();
    let error = run(&project.path(), None).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "Source file over the size limit of {} bytes: src/oversize.ts",
            archkeel_snapshot::MAX_FILE_BYTES
        )
    );
}

#[test]
fn aggregate_input_refused_before_configuration_or_compiler() {
    let project = Tree::new(&[]);
    for i in 0..17 {
        std::fs::File::create(project.root.join(format!("source{i:02}.ts")))
            .unwrap()
            .set_len(archkeel_snapshot::MAX_FILE_BYTES)
            .unwrap();
    }
    let error = run(&project.path(), None).unwrap_err();
    assert!(error.to_string().contains("scan input exceeds"), "{error}");
}

#[test]
fn repeated_programs_release_checks_and_rebind_signatures() {
    let project = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node","downlevelIteration":true}}"#,
        ),
        ("src/main.ts", "import { f } from './other'; f();"),
        ("src/other.ts", "export function f() {}"),
    ]);
    let benchmark = Tree::new(&[("config.json", r#"{"include":["src/**/*.ts"]}"#)]);
    for n in 0..3 {
        let err = run(&project.path(), None).unwrap_err();
        assert_eq!(err.to_string(), "invalid compiler configuration");
        std::fs::write(
            project.root.join("src/other.ts"),
            format!("{}export function f() {{}}", " ".repeat(n)),
        )
        .unwrap();
        let reply = run(&project.path(), Some(&benchmark.root.join("config.json"))).unwrap();
        assert_eq!(reply.config, COMPARISON);
        assert_eq!(reply.files, 2);
        assert_eq!(
            reply.sites,
            [Site {
                call: Span {
                    file: "/work/src/main.ts".into(),
                    start: 29,
                    end: 32
                },
                declaration: Some(Span {
                    file: "/work/src/other.ts".into(),
                    start: n as u32,
                    end: 22 + n as u32
                })
            }]
        );
    }
}

#[test]
fn project_config_preserves_unicode_offsets_and_missing_declarations() {
    let project = Tree::new(&[
        ("tsconfig.json", r#"{"files":["entry.ts"]}"#),
        (
            "entry.ts",
            "/*ä*/neverDefined(); const text='h'; text.toUpperCase();",
        ),
        ("excluded.ts", "alsoMissing();"),
    ]);
    let evidence = run(&project.path(), None).unwrap();
    assert_eq!(evidence.files, 1);
    assert_eq!(evidence.count, 2);
    assert_eq!(
        evidence.sites[0],
        Site {
            call: Span {
                file: "/work/entry.ts".into(),
                start: 6,
                end: 20
            },
            declaration: None
        }
    );
    assert!(
        evidence.sites[1]
            .declaration
            .as_ref()
            .unwrap()
            .file
            .ends_with("lib.es5.d.ts")
    );
}
