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

#[test]
fn a_collected_project_blocks_its_language_until_it_is_applied() {
    let root = scratch("discovery-batch");
    let setup = "from setuptools import setup\nsetup(name='x')\n";
    for (path, text) in [
        ("a/tsconfig.json", r#"{"include":["*.ts"]}"#),
        ("a/index.ts", "export const a = 1;"),
        ("b/tsconfig.json", r#"{"include":["*.ts"]}"#),
        ("b/index.ts", "export const b = 1;"),
        ("c/setup.py", setup),
        // `c/sub` is a package of `c` and has its own manifest.
        ("c/sub/__init__.py", ""),
        ("c/sub/setup.py", setup),
        ("c/sub/inner/__init__.py", ""),
    ] {
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), text).unwrap();
    }
    commit(&root);
    let input = identity(root.to_str().unwrap());
    let directories = crate::ContractFiles::directory(&input, 1 << 26, None).unwrap();
    let prepare =
        || LanguagePrepared::prepare_discovery(&input, &directories, true, None, None).unwrap();

    let mut projects = prepare().projects;
    let ids: Vec<_> = projects.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c", "c/sub"]);
    let mut collected: Vec<Collected> = projects.iter().map(|_| None).collect();
    let owners = BTreeMap::new();
    // The batch of `a` also collects `c`. The batch of `b` starts before `c` is applied.
    for first in [0, 1] {
        collect_batch(&mut projects, &mut collected, first, &owners, None, true).unwrap();
    }
    assert!(collected[1].is_some() && collected[2].is_some());
    assert!(projects[3].prepared.is_some(), "`c` can still own `c/sub`");

    let found = prepare().collect(None, true).unwrap();
    let scans: Vec<_> = found.scans.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(scans, ["a", "b", "c"]);
    assert!(found.failures.is_empty());
}
