// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::HashSet;
use std::path::Path;

use archkeel_source::test_tree::Tree;

use super::Types;

fn failure(files: &[(&str, &str)]) -> Option<String> {
    let tree = Tree::new(files);
    let root = tree.path();
    Types::read(
        Path::new(&root),
        Path::new("/sources"),
        &[],
        (&HashSet::new(), &HashSet::new()),
    )
    .err()
}

#[test]
fn a_missing_damaged_or_unknown_report_gives_no_types() {
    let index = "pyrefly.pysa.json";
    for (files, expected) in [
        (
            vec![("other.json", "{}")],
            "Pyrefly type report pyrefly.pysa.json",
        ),
        (
            vec![(index, "{\"format_version\": 1, \"mod")],
            "Pyrefly type report pyrefly.pysa.json",
        ),
        (
            vec![(index, "{\"format_version\": 2, \"modules\": {}}")],
            "Pyrefly type report format 2",
        ),
    ] {
        let found = failure(&files).unwrap();
        assert!(found.starts_with(expected), "{found}");
    }
    assert_eq!(
        failure(&[(index, "{\"format_version\": 1, \"modules\": {}}")]),
        None
    );
}
