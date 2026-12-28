// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_source::test_tree::Tree;

use super::*;

fn selected(source_tree: &mut SourceTree, roots: &[String], exclude: bool) -> Vec<String> {
    scope(source_tree, roots, exclude, &[], false).selected
}

#[test]
fn the_walk_selects_python_files_in_the_order_of_their_parts() {
    let tree = Tree::new(&[
        ("src/a.b/c.py", ""),
        ("src/a/b.py", ""),
        ("src/.hidden/e.py", ""),
        ("src/__pycache__/f.py", ""),
        ("src/Up.PY", ""),
        ("src/tests/test_x.py", ""),
        ("other/o.py", ""),
    ]);
    let mut source_tree = SourceTree::new(&tree.path());
    let roots = ["src".to_owned()];
    let all = selected(&mut source_tree, &roots, false);
    assert_eq!(
        all,
        [
            "src/.hidden/e.py",
            "src/a/b.py",
            "src/a.b/c.py",
            "src/tests/test_x.py"
        ]
    );
    assert!(!selected(&mut source_tree, &roots, true).contains(&"src/tests/test_x.py".to_owned()));
}

#[test]
fn a_test_source_is_named_by_a_directory_or_by_the_file_name() {
    assert!(is_test_source("pkg/tests/helpers.py"));
    assert!(is_test_source("pkg/test_api.py"));
    assert!(is_test_source("pkg/api_test.py"));
    assert!(!is_test_source("tests"));
    assert!(!is_test_source("pkg/testing.py"));
    assert!(!is_test_source("pkg/contest.py"));
}

#[cfg(unix)]
#[test]
fn a_dangling_link_is_selected_and_kept_as_unseen() {
    let tree = Tree::new(&[("src/a.py", "")]);
    let src = std::path::Path::new(&tree.path()).join("src");
    std::os::unix::fs::symlink("missing.py", src.join("dangling.py")).unwrap();
    std::os::unix::fs::symlink("missing", src.join("dangling_dir")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    let found = scope(&mut source_tree, &["src".to_owned()], false, &[], false);
    assert_eq!(found.selected, ["src/a.py", "src/dangling.py"]);
    assert_eq!(
        found.unseen,
        [Unseen::Missing("src/dangling.py".to_owned())]
    );
    assert_eq!(found.unseen[0].reason(&source_tree), None);
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_is_unseen_with_its_reason() {
    use std::os::unix::ffi::OsStrExt;
    let tree = Tree::new(&[("src/a.py", "")]);
    let src = std::path::Path::new(&tree.path()).join("src");
    std::fs::write(src.join(std::ffi::OsStr::from_bytes(b"caf\xe9.py")), "").unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    let found = scope(&mut source_tree, &["src".to_owned()], false, &[], false);
    assert_eq!(found.unseen.len(), 1);
    let reason = found.unseen[0].reason(&source_tree).unwrap();
    assert!(
        reason.starts_with("Source name is not UTF-8: src/caf"),
        "{reason}"
    );
}

#[cfg(unix)]
fn fifo(path: &std::path::Path) {
    let made = std::process::Command::new("mkfifo").arg(path).status();
    assert!(made.is_ok_and(|status| status.success()));
}

#[cfg(unix)]
#[test]
fn a_fifo_named_py_is_unseen_and_never_read() {
    let tree = Tree::new(&[("src/a.py", ""), ("src/__pycache__/c.py", "")]);
    let src = std::path::Path::new(&tree.path()).join("src");
    fifo(&src.join("pipe.py"));
    fifo(&src.join("__pycache__/pipe.py"));
    fifo(&src.join("test_pipe.py"));
    std::os::unix::fs::symlink("pipe.py", src.join("link.py")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    let found = scope(&mut source_tree, &["src".to_owned()], true, &[], false);
    assert_eq!(found.selected, ["src/a.py"]);
    let expected = ["src/link.py", "src/pipe.py"].map(|rel| Unseen::Special(rel.to_owned()));
    assert_eq!(found.unseen, expected);
    let reason = found.unseen[1].reason(&source_tree).unwrap();
    assert_eq!(reason, "Source is not a regular file: src/pipe.py");
    let all = scope(&mut source_tree, &["src".to_owned()], false, &[], false);
    assert_eq!(all.unseen.len(), 3);
}

#[cfg(unix)]
#[test]
fn a_dangling_link_under_pycache_is_not_selected() {
    let tree = Tree::new(&[("src/__pycache__/c.py", "")]);
    let cache = std::path::Path::new(&tree.path()).join("src/__pycache__");
    std::os::unix::fs::symlink("missing.py", cache.join("dangling.py")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    let found = scope(&mut source_tree, &["src".to_owned()], false, &[], false);
    assert!(found.selected.is_empty());
    assert!(found.unseen.is_empty());
}

#[cfg(unix)]
#[test]
fn a_dangling_link_to_a_stub_or_compiled_module_is_foreign() {
    let tree = Tree::new(&[("src/a.py", "")]);
    let src = std::path::Path::new(&tree.path()).join("src");
    for name in ["a.pyi", "b.pyi", "c.pyw", "d.so", "e.pyd", "f.pyc", "g.md"] {
        std::os::unix::fs::symlink("missing", src.join(name)).unwrap();
    }
    let mut source_tree = SourceTree::new(&tree.path());
    let found = scope(&mut source_tree, &["src".to_owned()], false, &[], false);
    assert_eq!(found.selected, ["src/a.py"]);
    // `a.pyi` is beside its source (AD-472).
    let foreign = [
        "src/b.pyi",
        "src/c.pyw",
        "src/d.so",
        "src/e.pyd",
        "src/f.pyc",
    ];
    assert_eq!(found.foreign, foreign);
}

#[cfg(unix)]
#[test]
fn a_link_to_a_test_source_is_a_test_source() {
    let tree = Tree::new(&[("src/real/test_a.py", "")]);
    let src = std::path::Path::new(&tree.path()).join("src");
    std::os::unix::fs::symlink("real/test_a.py", src.join("alias.py")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    let roots = ["src".to_owned()];
    assert!(selected(&mut source_tree, &roots, true).is_empty());
    let all = scope(&mut source_tree, &roots, false, &[], false);
    assert!(all.tests.contains("src/alias.py"));
    assert!(all.tests.contains("src/real/test_a.py"));
    assert_eq!(all.selected, ["src/alias.py", "src/real/test_a.py"]);
}

#[test]
fn explicit_scan_exclude_keeps_production_test_named_files_and_skips_excluded_paths() {
    let tree = Tree::new(&[
        ("datamimic_ce/engine/test_result_exporter.py", ""),
        ("datamimic_ce/interfaces/data_mimic_test.py", ""),
        ("tests_ce/conftest.py", "import sys\n"),
        ("datamimic_ce/tests/unit_helper.py", ""),
    ]);
    let mut source_tree = SourceTree::new(&tree.path());
    let excluded = ["tests_ce".to_owned()];
    let roots = ["datamimic_ce".to_owned()];
    // Even if `exclude_tests` is true alongside authoritative `scan.exclude`, production modules
    // named `test_*.py` / `*_test.py` remain selected while explicit exclusions are dropped.
    let found = scope(&mut source_tree, &roots, true, &excluded, false);
    assert_eq!(found.excluded, ["datamimic_ce/tests/unit_helper.py"]);
    assert!(found.tests.is_empty());
    let all = scope(&mut source_tree, &roots, false, &excluded, false);
    assert_eq!(all.tests.len(), 1);
    assert!(all.tests.contains("datamimic_ce/tests/unit_helper.py"));
    assert_eq!(
        found.selected,
        [
            "datamimic_ce/engine/test_result_exporter.py",
            "datamimic_ce/interfaces/data_mimic_test.py",
        ]
    );
}
