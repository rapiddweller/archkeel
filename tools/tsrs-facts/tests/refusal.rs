// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_snapshot::test_tree::Tree;
use std::process::Command;

#[test]
fn zod_3_24_2_refuses_both_removed_options_before_publication() {
    let project = Tree::new(&[
        ("tsconfig.json", include_str!("zod/tsconfig.json")),
        (
            "configs/tsconfig.base.json",
            include_str!("zod/configs/tsconfig.base.json"),
        ),
        ("src/main.ts", "function f() {} f();"),
    ]);
    for mode in ["--code-index", "--verification", "--exports"] {
        let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
            .arg(project.path())
            .arg(mode)
            .env_remove("TSRS_LIB_PATH")
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        let errors = String::from_utf8(result.stderr).unwrap();
        for code in ["TS5102", "TS5108"] {
            assert!(
                errors
                    .lines()
                    .any(|line| line.split_once(':').is_some_and(|(key, _)| key == code)),
                "{errors}"
            );
        }
    }
}
