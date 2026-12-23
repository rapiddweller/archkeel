// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3013: the runner checks the configured inputs against the Git inventory of the run.

use std::fs;

use crate::tests::{commit, identity, repository, scan};

#[test]
fn a_scan_root_that_only_an_ignored_directory_provides_is_refused() {
    let root = repository("H-typescript");
    fs::create_dir(root.join("gen")).unwrap();
    fs::write(root.join("gen/index.ts"), "export const x = 1;\n").unwrap();
    fs::write(root.join(".gitignore"), "gen/\n").unwrap();
    let config = root.join("archkeel.toml");
    let original = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        original.replace("roots = [\"src\"]", "roots = [\"gen\"]"),
    )
    .unwrap();
    commit(&root);
    let refusal = scan(&identity(root.to_str().unwrap()), 1 << 26)
        .err()
        .expect("the scan is refused");
    assert_eq!(refusal.part, "config");
    assert!(
        refusal
            .reason
            .contains("scan root is not a directory or file: gen"),
        "{}",
        refusal.reason
    );
}
