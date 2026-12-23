// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::fs;

use super::*;
use crate::repository::tests::scratch;
use crate::tests::{commit, identity};

#[test]
fn parallel_discovery_keeps_the_sequential_order_of_scans_and_failures() {
    let root = scratch("discovery-order");
    for (path, text) in [
        ("app/tsconfig.json", r#"{"include":["**/*.ts"]}"#),
        ("app/sub/tsconfig.json", r#"{"include":["*.ts"]}"#),
        ("app/sub/index.ts", "export const x = 1;"),
        ("py/pyproject.toml", "[project]\nname = 'svc'\n"),
        ("py/src/svc/__init__.py", "x = 1"),
    ] {
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), text).unwrap();
    }
    commit(&root);
    // The first batch holds `app` and `py`. `app/sub` has the language of `app` and runs after it.
    let input = identity(root.to_str().unwrap());
    let directories = crate::ContractFiles::directory(&input, 1 << 26, None).unwrap();
    let found = LanguagePrepared::prepare_discovery(&input, &directories, true, None, None)
        .unwrap()
        .collect(None, true)
        .unwrap();
    let scans: Vec<_> = found.scans.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(scans, ["app", "py"]);
    let failures: Vec<_> = found.failures.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(failures, ["app/sub"]);
    assert!(found.failures[0]
        .reason
        .contains("overlapping projects app and app/sub"));
}
