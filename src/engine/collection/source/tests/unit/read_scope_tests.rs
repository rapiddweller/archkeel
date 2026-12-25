// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: every collector that reads through `SourceTree::scoped` (#3013). A stored verdict
// stays valid only while its inputs stay the same, so a path outside the evidence key must be
// invisible: not read, not listed, not probed, and no problem.

use std::os::unix::fs::symlink;
use std::sync::Arc;

use super::*;
use crate::test_tree::Tree;

fn scoped(tree: &Tree, listed: &[&str]) -> SourceTree {
    let paths = listed.iter().map(|path| (*path).to_owned()).collect();
    SourceTree::scoped(&tree.path(), ReadScope::Inventory(Arc::new(paths)))
}

#[test]
fn a_file_outside_the_inventory_is_not_read_listed_or_probed() {
    let tree = Tree::new(&[
        ("src/a.py", "a"),
        ("src/gen.py", "ignored"),
        ("gen/x.py", "x"),
    ]);
    let mut source_tree = scoped(&tree, &["src/a.py"]);
    assert_eq!(
        source_tree.read("src/a.py").as_deref(),
        Some(b"a".as_slice())
    );
    assert!(source_tree.read("src/gen.py").is_none());
    assert!(!source_tree.is_file("src/gen.py"));
    assert!(!source_tree.readable("src/gen.py"));
    assert!(!source_tree.is_dir("gen"));
    assert_eq!(
        source_tree.entries("src"),
        (vec!["a.py".to_owned()], Vec::new())
    );
    assert_eq!(
        source_tree.entries("."),
        (Vec::new(), vec!["src".to_owned()])
    );
    assert!(!source_tree.reals.contains_key("src/gen.py"));
    assert!(!source_tree.reals.contains_key("gen"));
    assert!(source_tree.problems.is_empty());
    assert!(source_tree.refused().is_empty());
    assert_eq!(
        source_tree.inputs(|path, _, _| path.to_owned()),
        ["src/a.py"]
    );
}

#[test]
fn the_whole_tree_still_reads_every_file() {
    let tree = Tree::new(&[("src/gen.py", "ignored")]);
    let mut source_tree = SourceTree::new(&tree.path());
    assert!(source_tree.read("src/gen.py").is_some());
}

#[test]
fn a_link_to_a_tracked_file_is_read_with_the_digest_of_its_target() {
    let tree = Tree::new(&[("a.py", "same")]);
    symlink("a.py", tree.root.join("b.py")).unwrap();
    let mut source_tree = scoped(&tree, &["a.py", "b.py"]);
    assert_eq!(
        source_tree.read("b.py").as_deref(),
        Some(b"same".as_slice())
    );
    source_tree.read("a.py").unwrap();
    assert_eq!(
        source_tree.input_digest("a.py"),
        source_tree.input_digest("b.py")
    );
    assert!(source_tree.refused().is_empty());
}

// Case B: the target is inside the repository and not listed. A missing and an ignored target
// give the same result, so creating an ignored file cannot change a verdict (#3013).
#[test]
fn a_link_to_an_ignored_or_missing_file_is_a_hidden_entry() {
    let seen = |target: Option<&str>| {
        let tree = Tree::new(&[("a.py", "")]);
        if let Some(text) = target {
            std::fs::write(tree.root.join("gen.py"), text).unwrap();
        }
        symlink("gen.py", tree.root.join("b.py")).unwrap();
        let mut source_tree = scoped(&tree, &["a.py", "b.py"]);
        let found = (
            source_tree.read("b.py"),
            source_tree.is_file("b.py"),
            source_tree.entries("."),
            source_tree.hidden_entries("."),
            source_tree.unlisted().clone(),
        );
        assert!(source_tree.refused().is_empty());
        assert!(source_tree.problems.is_empty());
        found
    };
    let missing = seen(None);
    assert_eq!(missing, seen(Some("ignored")));
    assert_eq!(missing.3, [Hidden::Dangling("b.py".to_owned())]);
    assert_eq!(missing.4.iter().collect::<Vec<_>>(), ["b.py"]);
}

// Case C: an absolute target is refused even when it names a path inside the repository.
#[test]
fn an_absolute_link_into_the_repository_is_refused() {
    let tree = Tree::new(&[("a.py", "a")]);
    symlink(tree.root.join("a.py"), tree.root.join("b.py")).unwrap();
    let mut source_tree = scoped(&tree, &["a.py", "b.py"]);
    assert!(source_tree.read("b.py").is_none());
    assert_eq!(source_tree.refused().iter().collect::<Vec<_>>(), ["b.py"]);
    assert!(source_tree.unlisted().is_empty());
}

// Case C: a relative target above the root leaves the repository.
#[test]
fn a_relative_link_above_the_root_is_refused() {
    let tree = Tree::new(&[("src/a.py", "a")]);
    symlink("../../x.py", tree.root.join("src/b.py")).unwrap();
    let mut source_tree = scoped(&tree, &["src/a.py", "src/b.py"]);
    assert!(!source_tree.is_file("src/b.py"));
    assert_eq!(
        source_tree.refused().iter().collect::<Vec<_>>(),
        ["src/b.py"]
    );
}

// The target text resolves against the directory of the link, and a chain of listed links is
// followed through their texts.
#[test]
fn a_chain_of_listed_links_resolves_by_their_texts() {
    let tree = Tree::new(&[("src/a.py", "a"), ("lib/c.py", "c")]);
    symlink("../src/a.py", tree.root.join("lib/one.py")).unwrap();
    symlink("lib/one.py", tree.root.join("two.py")).unwrap();
    let mut source_tree = scoped(&tree, &["src/a.py", "lib/c.py", "lib/one.py", "two.py"]);
    assert_eq!(source_tree.read("two.py").as_deref(), Some(b"a".as_slice()));
    assert!(source_tree.refused().is_empty() && source_tree.unlisted().is_empty());
}

#[test]
fn a_link_outside_the_root_is_refused_as_a_gap() {
    let outside = Tree::new(&[("x.py", "outside")]);
    let tree = Tree::new(&[]);
    symlink(outside.root.join("x.py"), tree.root.join("b.py")).unwrap();
    let mut source_tree = scoped(&tree, &["b.py"]);
    assert!(source_tree.read("b.py").is_none());
    assert_eq!(source_tree.refused().iter().collect::<Vec<_>>(), ["b.py"]);
    assert!(source_tree.problems.is_empty());
}

#[test]
fn a_link_to_a_directory_follows_the_same_rule() {
    let tree = Tree::new(&[("src/a.py", "a"), ("gen/x.py", "ignored")]);
    symlink("src", tree.root.join("lib")).unwrap();
    symlink("gen", tree.root.join("out")).unwrap();
    let mut source_tree = scoped(&tree, &["src/a.py", "lib", "out"]);
    assert_eq!(
        source_tree.entries("lib"),
        (vec!["a.py".to_owned()], Vec::new())
    );
    assert_eq!(
        source_tree.read("lib/a.py").as_deref(),
        Some(b"a".as_slice())
    );
    assert!(!source_tree.is_dir("out"));
    assert!(source_tree.read("out/x.py").is_none());
    assert!(source_tree.refused().is_empty());
    assert_eq!(
        source_tree.unlisted().iter().collect::<Vec<_>>(),
        ["out", "out/x.py"]
    );
}

#[test]
fn a_link_cycle_ends_with_a_refusal() {
    let tree = Tree::new(&[]);
    symlink("c2", tree.root.join("c1")).unwrap();
    symlink("c1", tree.root.join("c2")).unwrap();
    let mut source_tree = scoped(&tree, &["c1", "c2"]);
    assert!(!source_tree.is_file("c1"));
    assert_eq!(source_tree.entries("."), (Vec::new(), Vec::new()));
    assert_eq!(
        source_tree.refused().iter().collect::<Vec<_>>(),
        ["c1", "c2"]
    );
}

#[test]
fn hidden_entries_name_only_listed_entries() {
    let tree = Tree::new(&[]);
    symlink("missing.py", tree.root.join("listed.py")).unwrap();
    symlink("missing.py", tree.root.join("ignored.py")).unwrap();
    let mut source_tree = scoped(&tree, &["listed.py"]);
    assert_eq!(
        source_tree.hidden_entries("."),
        [Hidden::Dangling("listed.py".to_owned())]
    );
}

#[test]
fn the_walk_without_links_lists_and_reads_only_the_inventory() {
    let tree = Tree::new(&[("lib/a.dart", "a"), ("lib/gen.dart", "ignored")]);
    let mut source_tree = scoped(&tree, &["lib/a.dart"]);
    assert_eq!(source_tree.check_root("lib"), listing::RootCheck::Contained);
    let names: Vec<_> = source_tree
        .listing("lib")
        .unwrap()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["a.dart"]);
    assert!(source_tree.read_walked("lib/gen.dart").is_none());
    assert!(source_tree.read_walked("lib/a.dart").is_some());
    assert!(source_tree.problems.is_empty());
}

// A dangling link names no entry. It stays a hidden entry and is not refused, as in the whole
// tree, so it cannot add a gap that the whole tree does not have (D1, case B).
#[test]
fn a_dangling_link_is_not_refused() {
    let tree = Tree::new(&[("a.py", "")]);
    symlink("nowhere", tree.root.join("gone")).unwrap();
    let mut source_tree = scoped(&tree, &["a.py", "gone"]);
    assert!(!source_tree.is_file("gone"));
    assert_eq!(source_tree.real("gone"), None);
    assert!(source_tree.refused().is_empty());
    assert_eq!(
        source_tree.hidden_entries("."),
        [Hidden::Dangling("gone".to_owned())]
    );
    assert_eq!(source_tree.unlisted().iter().collect::<Vec<_>>(), ["gone"]);
}

// Consumer: the file-size measurement (`runner/src/file_sizes.rs`). It reads with its own budget,
// which is larger than the collector limit, and through the same read scope.
#[test]
fn a_bounded_read_has_its_own_budget_and_the_same_scope() {
    let large = "x".repeat(usize::try_from(MAX_FILE_BYTES).unwrap_or(usize::MAX) + 1);
    let tree = Tree::new(&[("large.py", large.as_str()), ("gen.py", "ignored")]);
    symlink("gen.py", tree.root.join("link.py")).unwrap();
    let mut source_tree = scoped(&tree, &["large.py", "link.py"]);
    let budget = 2 * MAX_FILE_BYTES;
    assert_eq!(
        source_tree
            .read_bounded("large.py", budget)
            .map(|raw| raw.len()),
        Some(large.len())
    );
    assert!(source_tree.read_bounded("large.py", 8).is_none());
    assert!(source_tree.read_bounded("link.py", budget).is_none());
    assert!(source_tree.read_bounded("gen.py", budget).is_none());
    // A bounded read is no input; the collector read keeps its own limit.
    assert!(source_tree.inputs(|path, _, _| path.to_owned()).is_empty());
    assert!(source_tree.read("large.py").is_none());
    assert!(source_tree.size_gap("large.py").is_some());
}

#[test]
fn a_link_outside_the_inventory_is_no_link_of_the_tree() {
    let tree = Tree::new(&[("a.py", "")]);
    symlink("a.py", tree.root.join("ignored.py")).unwrap();
    symlink("a.py", tree.root.join("listed.py")).unwrap();
    let source = scoped(&tree, &["a.py", "listed.py"]);
    assert!(!source.is_link("ignored.py"));
    assert!(source.is_link("listed.py"));
    assert!(SourceTree::new(&tree.path()).is_link("ignored.py"));
}

// The name of the link decides, so a missing and an ignored target give one result (#3133).
#[test]
fn an_unlisted_link_can_be_a_directory_only_without_an_extension() {
    let seen = |present: bool| {
        let tree = Tree::new(&[("src/a.py", "")]);
        for name in ["gen", "data.json", "notes.md", "mod.py"] {
            if present {
                std::fs::create_dir_all(tree.root.join("gen").join(name)).unwrap();
            }
            symlink(format!("../gen/{name}"), tree.root.join("src").join(name)).unwrap();
        }
        let listed = [
            "src/a.py",
            "src/gen",
            "src/data.json",
            "src/notes.md",
            "src/mod.py",
        ];
        let mut source_tree = scoped(&tree, &listed);
        let entries = source_tree.entries("src");
        assert_eq!(source_tree.entries("src/gen"), (Vec::new(), Vec::new()));
        let mut links = source_tree.listing("src").unwrap();
        links.retain(|(_, entry)| *entry == listing::Entry::Link { to_directory: true });
        (entries, links)
    };
    let missing = seen(false);
    assert_eq!(missing, seen(true));
    assert_eq!(missing.0, (vec!["a.py".to_owned()], vec!["gen".to_owned()]));
    let gen = (
        "gen".to_owned(),
        listing::Entry::Link { to_directory: true },
    );
    assert_eq!(missing.1, [gen]);
}
