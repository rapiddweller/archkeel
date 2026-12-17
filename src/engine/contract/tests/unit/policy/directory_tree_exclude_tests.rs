// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `scan.exclude` of the root node: the node walk skips the listed directories and never hides a component of the
//! tree.

use super::semantic_tests::{node, refusal, repo};
use super::*;
use serde_json::{json, Value};

/// A test fixture holds its own root contract: below the root it is a node with `rules`, which a child may not hold.
fn fixture_root() -> Value {
    let mut fixture = node("fixture");
    fixture["rules"] = json!([]);
    fixture
}

fn with_exclude(paths: Value) -> Value {
    let mut root = node("system");
    root["scan"] = json!({"exclude": paths});
    root
}

#[test]
fn an_excluded_directory_with_a_nested_root_contract_is_skipped_by_the_node_walk() {
    let tree = assemble_directory_tree(&repo(
        with_exclude(json!(["fixtures"])),
        &[("fixtures", fixture_root()), ("shell", node("shell"))],
    ))
    .expect("the fixture is outside the walk");
    let files: Vec<String> = tree.documents.keys().cloned().collect();
    assert!(
        files.iter().all(|file| !file.starts_with("fixtures")),
        "{files:?}"
    );
    assert!(
        files.iter().any(|file| file == "shell/.archkeel.json"),
        "{files:?}"
    );
}

#[test]
fn the_same_directory_that_is_not_excluded_is_refused_by_name() {
    let text = refusal(node("system"), &[("fixtures", fixture_root())]);
    assert!(text.contains("fixtures/.archkeel.json"), "{text}");
    let other = refusal(
        with_exclude(json!(["generated"])),
        &[("fixtures", fixture_root())],
    );
    assert!(other.contains("fixtures/.archkeel.json"), "{other}");
}

#[test]
fn an_excluded_directory_below_a_node_is_skipped_and_its_sibling_is_not() {
    let tree = assemble_directory_tree(&repo(
        with_exclude(json!(["native/fixtures"])),
        &[
            ("native", node("native")),
            ("native/fixtures", fixture_root()),
            ("native/eval", node("eval")),
        ],
    ))
    .expect("only native/fixtures is skipped");
    let files: Vec<String> = tree.documents.keys().cloned().collect();
    assert!(
        files
            .iter()
            .any(|file| file == "native/eval/.archkeel.json"),
        "{files:?}"
    );
    assert!(
        files.iter().all(|file| !file.contains("fixtures")),
        "{files:?}"
    );
}

#[test]
fn an_excluded_path_that_does_not_exist_is_no_error() {
    assert_eq!(
        refusal(with_exclude(json!(["node_modules", "native/target"])), &[]),
        "assembled"
    );
}

#[test]
fn an_excluded_path_that_is_absolute_or_leaves_the_repository_is_refused_by_name() {
    for bad in ["/etc", "../outside", "a/../b", "a:b", "a//b", "a/"] {
        let text = refusal(with_exclude(json!([bad])), &[]);
        assert!(
            text.contains("SafePath") && text.contains(bad),
            "{bad}: {text}"
        );
    }
    let empty = refusal(with_exclude(json!([])), &[]);
    assert!(empty.contains("at least 1 item"), "{empty}");
}

#[test]
fn a_scan_that_states_only_part_of_its_measuring_area_is_refused() {
    let mut root = node("system");
    root["scan"] = json!({"language": "rust", "exclude": ["fixtures"]});
    let text = refusal(root, &[]);
    assert!(
        text.contains("language") && text.contains("together"),
        "{text}"
    );
}

#[test]
fn the_tree_states_what_the_node_walk_skipped() {
    let tree = assemble_directory_tree(&repo(
        with_exclude(json!(["fixtures", "node_modules", "native/target"])),
        &[("fixtures", fixture_root()), ("shell", node("shell"))],
    ))
    .expect("a foreign root contract is no boundary of this tree");
    // Sorted; a path that does not exist stays in the list. One node file of an excluded directory was skipped.
    assert_eq!(tree.excluded, ["fixtures", "native/target", "node_modules"]);
    assert_eq!(tree.skipped_node_files, 1);
}

#[test]
fn an_exclude_never_hides_a_component_of_this_tree() {
    let text = refusal(
        with_exclude(json!(["shell"])),
        &[("shell", node("shell")), ("fixtures", fixture_root())],
    );
    assert_eq!(text, "exclude hides component shell at shell", "{text}");

    // A child component declaring `scan` (without root-only `rules`/`declarations`/`scan.exclude`)
    // is still a component of THIS tree and must never be hidden by root `scan.exclude`.
    let mut part = node("shell");
    part["scan"] = json!({"language": "python", "roots": ["shell"], "namespace": "shell"});
    let part_refusal = refusal(with_exclude(json!(["shell"])), &[("shell", part)]);
    assert_eq!(
        part_refusal, "exclude hides component shell at shell",
        "{part_refusal}"
    );
}

#[test]
fn a_grant_to_a_component_declared_only_in_an_excluded_directory_is_refused() {
    let mut foreign = fixture_root();
    foreign["id"] = json!("ghost");
    let mut root = with_exclude(json!(["fixtures"]));
    root["requires"] =
        json!([{"component": "ghost", "rationale": "Use the fixture.", "through": []}]);
    let text = refusal(root, &[("fixtures", foreign)]);
    assert!(
        text.contains("SM2") && text.contains("ghost") && text.contains("no node declares"),
        "{text}"
    );
}

#[test]
fn child_scan_roots_and_tsconfig_must_stay_inside_component_directory() {
    let root = json!({
        "schema": "archkeel-contract-6",
        "id": "workspace",
        "responsibilities": ["Hold child."],
        "rules": []
    });
    for bad_root in ["src", ".", "child2/src"] {
        let mut child = node("child");
        child["scan"] = json!({"language": "python", "roots": [bad_root], "namespace": "c"});
        let text = refusal(root.clone(), &[("child", child)]);
        assert!(
            text.contains("scan.roots") && text.contains("child/"),
            "{bad_root}: {text}"
        );
    }
    let mut bad_ts = node("child");
    bad_ts["scan"] = json!({
        "language": "typescript",
        "roots": ["child/src"],
        "namespace": "c",
        "tsconfig": "tsconfig.json"
    });
    let ts_text = refusal(root.clone(), &[("child", bad_ts)]);
    assert!(
        ts_text.contains("scan.tsconfig") && ts_text.contains("child/"),
        "{ts_text}"
    );

    // Positive control: repo-relative roots and tsconfig inside `child/` are accepted.
    let mut good = node("child");
    good["scan"] = json!({
        "language": "typescript",
        "roots": ["child/src"],
        "namespace": "c",
        "tsconfig": "child/tsconfig.json"
    });
    let tree = assemble_directory_tree(&repo(root, &[("child", good)])).unwrap();
    assert_eq!(tree.comparison().components().len(), 2);
}
