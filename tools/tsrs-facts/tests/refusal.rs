// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_snapshot::test_tree::Tree;
use std::process::Command;

#[test]
fn inherited_obsolete_options_refuse_publication() {
    let project = Tree::new(&[
        ("tsconfig.json", r#"{"extends":"./base.json"}"#),
        (
            "base.json",
            r#"{"compilerOptions":{"moduleResolution":"node","downlevelIteration":true}}"#,
        ),
        ("src/main.ts", "function f() {} f();"),
    ]);
    let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
        .arg(project.path())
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
                .any(|line| line.split_ascii_whitespace().next() == Some(code)),
            "{errors}"
        );
    }
}
