// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use archkeel_snapshot::test_tree::Tree;
use tsrs_core::{CompilerOptions, ModuleResolutionKind, ScriptTarget};

#[test]
fn output_size_accepts_the_limit_and_refuses_more() {
    use std::io::Write;
    let mut size = OutputSize((64 << 20) - 1);
    assert!(size.write_all(b"a").is_ok());
    assert!(size.write_all(b"b").is_err());
}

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
fn oversize_refused_before_parsing() {
    let project = Tree::new(&[("tsconfig.json", "{}"), ("src/oversize.ts", "")]);
    std::fs::File::create(project.root.join("src/oversize.ts"))
        .unwrap()
        .set_len(400 * 1024 * 1024)
        .unwrap();
    let error = work::bounded(|| inspect(Request::new(project.path())))
        .map_err(|e| e.to_string().into())
        .and_then(|result| result)
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        format!(
            "Source file over the size limit of {} bytes: src/oversize.ts",
            archkeel_snapshot::MAX_FILE_BYTES
        )
    );
}

#[test]
fn aggregate_input_refused_before_parsing() {
    let project = Tree::new(&[("tsconfig.json", "{}")]);
    for i in 0..17 {
        std::fs::File::create(project.root.join(format!("source{i:02}.ts")))
            .unwrap()
            .set_len(archkeel_snapshot::MAX_FILE_BYTES)
            .unwrap();
    }
    let error = work::bounded(|| inspect(Request::new(project.path())))
        .map_err(|e| e.to_string().into())
        .and_then(|result| result)
        .err()
        .unwrap();
    assert!(error.to_string().contains("scan input exceeds"), "{error}");
}

#[test]
fn oversized_installed_runtime_retains_the_import_and_its_gap() {
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"Node16"},"include":["src"]}"#,
        ),
        (
            "src/app.ts",
            "import { x } from 'pkg'; export const value = x;",
        ),
        (
            "node_modules/pkg/package.json",
            r#"{"types":"index.d.ts","main":"index.js"}"#,
        ),
        (
            "node_modules/pkg/index.d.ts",
            "export declare const x: number;",
        ),
        ("node_modules/pkg/index.js", ""),
    ]);
    std::fs::File::create(tree.root.join("node_modules/pkg/index.js"))
        .unwrap()
        .set_len(archkeel_snapshot::MAX_FILE_BYTES + 1)
        .unwrap();
    let mut request = Request::new(tree.path());
    request.mode = Mode::Verification;
    let scan = work::bounded(|| inspect(request)).unwrap().unwrap().scan;
    assert_eq!(scan.files[0].path, "src/app.ts");
    assert!(!scan.files[0].imports.is_empty());
    assert!(
        scan.gaps.iter().any(|gap| gap.reason.contains("size limit")
            && gap.reason.contains("node_modules/pkg/index.js"))
    );
}
