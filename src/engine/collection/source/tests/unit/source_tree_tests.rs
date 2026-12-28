// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the coverage gaps of the reply. A part of the tree that the collector cannot read
// must be visible as a problem, so that the collection is never complete by omission.

use super::*;
use crate::test_tree::Tree;

#[test]
fn physical_lines_use_the_captured_utf8_input_only() {
    let tree = Tree::new(&[("a", "one\r\ntwo\u{2028}three"), ("empty", "")]);
    fs::write(tree.root.join("binary"), [0xff]).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    for path in ["a", "empty", "binary"] {
        source_tree.read(path).unwrap();
    }
    fs::write(tree.root.join("a"), "changed").unwrap();
    let mut files = ["a", "empty", "binary", "missing"].map(|path| {
        FileFact::of(
            (path, path),
            false,
            None,
            "evidence".to_owned(),
            archkeel_facts::envelope::Publication::ImportsOnly,
        )
    });
    source_tree.measure_files(&mut files);
    assert_eq!(
        files.map(|file| file.physical_lines),
        [Some(3), Some(0), None, None]
    );
}

#[test]
fn captured_input_keeps_bytes_and_digest_after_a_change() {
    let tree = Tree::new(&[("src/a.js", "before")]);
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.capture("src/a.js").as_deref(),
        Some(b"before".as_slice())
    );
    let before = source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned()));
    fs::write(tree.root.join("src/a.js"), "after").unwrap();
    assert_eq!(
        source_tree.read("src/a.js").as_deref(),
        Some(b"before".as_slice())
    );
    assert_eq!(
        source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned())),
        before
    );
}

#[test]
fn read_rejects_a_change_since_an_earlier_read() {
    let tree = Tree::new(&[("src/a.js", "before")]);
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.read("src/a.js").as_deref(),
        Some(b"before".as_slice())
    );
    source_tree.select("src/a.js");
    let before =
        source_tree.inputs(|path, digest, selected| (path.to_owned(), digest.to_owned(), selected));
    fs::write(tree.root.join("src/a.js"), "after").unwrap();
    assert!(source_tree.read("src/a.js").is_none());
    assert_eq!(
        source_tree.inputs(|path, digest, selected| (path.to_owned(), digest.to_owned(), selected)),
        before
    );
    assert!(source_tree
        .problems
        .contains("SourceTree input changed during collection"));
}

#[cfg(unix)]
#[test]
fn read_rejects_a_change_since_an_alias_was_read() {
    let tree = Tree::new(&[("src/a.js", "before")]);
    std::os::unix::fs::symlink("a.js", tree.root.join("src/alias.js")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.read("src/alias.js").as_deref(),
        Some(b"before".as_slice())
    );
    let before = source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned()));
    fs::write(tree.root.join("src/a.js"), "after").unwrap();
    assert!(source_tree.read("src/a.js").is_none());
    assert_eq!(
        source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned())),
        before
    );
    assert!(source_tree
        .problems
        .contains("SourceTree input changed during collection"));
}

#[test]
fn capture_rejects_a_change_since_an_earlier_read() {
    let tree = Tree::new(&[("src/a.js", "before")]);
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.read("src/a.js").as_deref(),
        Some(b"before".as_slice())
    );
    let before = source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned()));
    fs::write(tree.root.join("src/a.js"), "after").unwrap();
    assert!(source_tree.capture("src/a.js").is_none());
    assert_eq!(
        source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned())),
        before
    );
    assert!(source_tree
        .problems
        .contains("SourceTree input changed during collection"));
}

#[cfg(unix)]
#[test]
fn captured_input_is_reused_through_a_symlink_alias() {
    let tree = Tree::new(&[("src/a.js", "before")]);
    std::os::unix::fs::symlink("a.js", tree.root.join("src/alias.js")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.capture("src/a.js").as_deref(),
        Some(b"before".as_slice())
    );
    fs::write(tree.root.join("src/a.js"), "after").unwrap();
    assert_eq!(
        source_tree.read("src/alias.js").as_deref(),
        Some(b"before".as_slice())
    );
    let inputs = source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned()));
    assert_eq!(inputs.len(), 2);
    assert_eq!(inputs[0].1, inputs[1].1);
}

#[cfg(unix)]
#[test]
fn capture_rejects_a_change_since_an_alias_was_read() {
    let tree = Tree::new(&[("src/a.js", "before")]);
    std::os::unix::fs::symlink("a.js", tree.root.join("src/alias.js")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.read("src/alias.js").as_deref(),
        Some(b"before".as_slice())
    );
    let before = source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned()));
    fs::write(tree.root.join("src/a.js"), "after").unwrap();
    assert!(source_tree.capture("src/a.js").is_none());
    assert_eq!(
        source_tree.inputs(|path, digest, _| (path.to_owned(), digest.to_owned())),
        before
    );
    assert!(source_tree
        .problems
        .contains("SourceTree input changed during collection"));
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_is_a_problem() {
    use std::os::unix::fs::PermissionsExt;

    let tree = Tree::new(&[("src/open/a.ts", ""), ("src/locked/b.ts", "")]);
    let locked = tree.root.join("src/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // A superuser can read the directory anyway, so the case does not exist for it.
    let readable = fs::read_dir(&locked).is_ok();
    let mut source_tree = SourceTree::new(&tree.path());
    let (_, directories) = source_tree.entries("src");
    let (files, _) = source_tree.entries("src/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        eprintln!("skipped: the superuser can read a directory with mode 000");
        return;
    }
    assert_eq!(directories, ["locked", "open"]);
    assert!(files.is_empty());
    let problems: Vec<&String> = source_tree.problems.iter().collect();
    assert_eq!(problems, ["Unreadable source directory: src/locked"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_is_a_problem() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let tree = Tree::new(&[("src/a.ts", "")]);
    fs::write(
        tree.root.join("src").join(OsStr::from_bytes(b"b\xff.ts")),
        "",
    )
    .unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    let (files, _) = source_tree.entries("src");
    assert_eq!(files, ["a.ts"]);
    let problems: Vec<&String> = source_tree.problems.iter().collect();
    assert_eq!(problems, ["Source name is not UTF-8: src/b\u{fffd}.ts"]);
}

// Consumer: the bound on one file read. A file over the limit is never held in memory, and the
// collection names it, so the collection is never complete by omission.

#[test]
fn a_file_over_the_size_limit_is_not_read() {
    let at_limit = "a".repeat(MAX_FILE_BYTES as usize);
    let over_limit = "a".repeat(MAX_FILE_BYTES as usize + 1);
    let tree = Tree::new(&[("src/at.ts", &at_limit), ("src/over.ts", &over_limit)]);
    let mut source_tree = SourceTree::new(&tree.path());

    assert_eq!(
        source_tree.read("src/at.ts").map(|raw| raw.len()),
        Some(at_limit.len())
    );
    assert_eq!(source_tree.read("src/over.ts"), None);
    assert_eq!(
        source_tree.size_gap("src/over.ts").as_deref(),
        Some("Source file over the size limit of 4194304 bytes: src/over.ts")
    );
    assert_eq!(source_tree.size_gap("src/at.ts"), None);
    let inputs = source_tree.inputs(|path, _, _| path.to_owned());
    assert_eq!(inputs, ["src/at.ts"]);
}

#[test]
fn a_file_over_the_size_limit_is_refused_once_and_then_at_once() {
    let over_limit = "a".repeat(MAX_FILE_BYTES as usize + 1);
    let tree = Tree::new(&[("src/over.ts", &over_limit), ("src/ok.ts", "x")]);
    let mut source_tree = SourceTree::new(&tree.path());
    assert!(!source_tree.readable("src/over.ts"));
    // The file is now known as too large: a second question reads nothing.
    std::fs::remove_file(tree.root.join("src/over.ts")).unwrap();
    assert!(!source_tree.readable("src/over.ts"));
    assert!(source_tree.size_gap("src/over.ts").is_some());
    assert!(source_tree.readable("src/ok.ts") && source_tree.readable("src/ok.ts"));
}

#[cfg(unix)]
#[test]
fn a_symlink_is_known_as_a_link_and_its_target_is_not() {
    let tree = Tree::new(&[("src/pkg/a.py", "")]);
    std::os::unix::fs::symlink("pkg", std::path::Path::new(&tree.path()).join("src/link")).unwrap();
    let source_tree = SourceTree::new(&tree.path());
    assert!(source_tree.is_link("src/link"));
    assert!(!source_tree.is_link("src/pkg"));
    assert!(!source_tree.is_link("../src"));
}

#[cfg(unix)]
#[test]
fn a_dangling_link_is_a_hidden_entry_and_a_good_link_is_not() {
    let tree = Tree::new(&[("src/a.py", "")]);
    let src = std::path::Path::new(&tree.path()).join("src");
    std::os::unix::fs::symlink("missing.py", src.join("dangling.py")).unwrap();
    std::os::unix::fs::symlink("a.py", src.join("good.py")).unwrap();
    let mut source_tree = SourceTree::new(&tree.path());
    assert_eq!(
        source_tree.hidden_entries("src"),
        [Hidden::Dangling("dangling.py".to_owned())]
    );
    assert_eq!(source_tree.entries("src").0, ["a.py", "good.py"]);
}
