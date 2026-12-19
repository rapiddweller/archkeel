// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeSet;
use std::fs;

use super::*;
use crate::cargo_metadata::CargoMetadata;
use crate::repository::tests::scratch;

#[test]
fn unread_cargo_config_is_reported() {
    let dir = scratch("cargo-config-unread");
    fs::create_dir_all(dir.join("crates/app/.cargo")).unwrap();
    fs::write(dir.join("crates/app/.cargo/config.toml"), "[source\n").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let problems = ancestor_configs(&root, &["crates/app/Cargo.toml".to_owned()]).1;
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].file, "crates/app/.cargo/config.toml");
    assert!(problems[0].reason.contains("Cannot read"));
}

#[test]
fn manifest_patch_and_replace_are_detected() {
    let text = r#"
[package]
name = "demo"
version = "0.1.0"

[patch.crates-io]
serde = { path = "../serde" }
alias = { path = "../foo", package = "real_pkg" }

[replace]
"rand:0.8.0" = { path = "../rand" }
"#;
    let found = manifest_overrides::parse("Cargo.toml", text).unwrap();
    assert_eq!(found.packages["serde"].line, 7);
    assert_eq!(found.packages["real_pkg"].line, 8);
    assert_eq!(found.packages["rand"].line, 11);
    assert!(found.all.is_none());
}

#[test]
fn quoted_url_patch_and_replace_with_hash_and_dot_are_detected() {
    let text = r#"
[patch."https://github.com/org/repo"]
foo = { path = "../foo" }

[patch."https://github.com/org/repo".serde]
path = "../serde"

[replace]
"https://github.com/org/repo#tokio:1.0.0" = { git = "https://example.com/tokio" }
"#;
    let found = manifest_overrides::parse("Cargo.toml", text).unwrap();
    assert!(found.packages.contains_key("foo"), "{:?}", found.packages);
    assert!(found.packages.contains_key("serde"), "{:?}", found.packages);
    assert!(found.packages.contains_key("tokio"), "{:?}", found.packages);
    assert!(found.all.is_none());
}

#[test]
fn dotted_patch_package_is_detected() {
    let text = "patch.crates-io.other_alias.package = \"real_other\"\n";
    let found = manifest_overrides::parse("Cargo.toml", text).unwrap();
    assert_eq!(found.packages["real_other"].line, 1);
    assert!(found.packages["real_other"].excerpt.contains("other_alias"));
}

#[test]
fn invalid_multiline_inline_table_is_rejected() {
    let text = r#"
[patch.crates-io]
alias = {
  package = "real_serde",
  path = "../evil",
}

[dependencies]
x = "1"
patch.crates-io.other_alias.package = "real_other"
"#;
    let problem = manifest_overrides::parse("Cargo.toml", text).unwrap_err();
    assert_eq!(problem.file, "Cargo.toml");
    assert!(problem.reason.contains("line 3"));
}

#[test]
fn ambiguous_patch_or_unreadable_manifest_withholds_all_proofs() {
    let problem = manifest_overrides::parse(
        "Cargo.toml",
        "[patch.crates-io]\nalias = {\n  path = \"../evil\"\n",
    )
    .unwrap_err();
    assert!(problem.reason.contains("line"));

    let invalid_dir = scratch("cargo-manifest-invalid");
    fs::write(
        invalid_dir.join("Cargo.toml"),
        "[patch.crates-io]\nalias = {\n  path = \"../evil\"\n",
    )
    .unwrap();
    let invalid_root = Root::of(invalid_dir.to_str().unwrap()).unwrap();
    let mut problems = Vec::new();
    let found = overrides(&invalid_root, &["Cargo.toml".to_owned()], &mut problems);
    assert!(found.all.is_some());
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].file, "Cargo.toml");
    assert!(problems[0].reason.contains("line "));

    let dir = scratch("cargo-manifest-unreadable");
    fs::write(dir.join("Cargo.toml"), [0xff, 0xfe]).unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut read_problems = Vec::new();
    assert!(overrides(
        &root,
        &["Cargo.toml".to_owned(), "missing/Cargo.toml".to_owned()],
        &mut read_problems
    )
    .all
    .is_some());
    assert_eq!(read_problems.len(), 2);
    assert_eq!(read_problems[0].file, "Cargo.toml");
    assert!(read_problems[0].reason.contains("UTF-8 at byte 0"));
    assert_eq!(read_problems[1].file, "missing/Cargo.toml");
    assert!(
        overrides(&root, &["Cargo.toml".to_owned()], &mut Vec::new())
            .all
            .is_some()
    );
    assert!(
        overrides(&root, &["missing/Cargo.toml".to_owned()], &mut Vec::new())
            .all
            .is_some()
    );
}

#[test]
fn virtual_workspace_root_patch_is_scanned_by_snapshot_for_roots() {
    let dir = scratch("cargo-virtual-ws-patch");
    fs::create_dir_all(dir.join("app/src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"app\"]\n[patch.crates-io]\nserde = { path = \"app\" }\n",
    )
    .unwrap();
    fs::write(
        dir.join("app/Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(dir.join("app/src/lib.rs"), "").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut cargo = CargoMetadata::new();
    let state = cargo.snapshot_for_roots(&root, &["app".to_owned()], &[]);
    assert!(
        matches!(
            state,
            archkeel_facts::cargo::CargoMetadataState::Available(_)
        ),
        "expected Available, got {state:?}"
    );
    if let archkeel_facts::cargo::CargoMetadataState::Available(snapshot) = state {
        assert!(
            snapshot.overrides.packages.contains_key("serde"),
            "expected virtual workspace root [patch] to be scanned: {:?}",
            snapshot.overrides
        );
    }
}

#[test]
fn crates_io_replacement_and_paths_override_affect_all_packages() {
    let dir = scratch("cargo-config-all");
    fs::create_dir_all(dir.join(".cargo")).unwrap();
    fs::write(
        dir.join(".cargo/config.toml"),
        "[source.crates-io]\n# local source\n\"replace-with\" = \"mirror\"\n",
    )
    .unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let found = overrides(&root, &[], &mut Vec::new());
    let evidence = found.all.unwrap();
    assert_eq!(evidence.rel, ".cargo/config.toml");
    assert_eq!(evidence.line, 3);
    assert_eq!(evidence.excerpt, "\"replace-with\" = \"mirror\"");
}

#[test]
fn lock_file_reads_supported_version_and_dependencies() {
    let dir = scratch("cargo-lock");
    fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\ndependencies = [\"serde 1.0.0\"]\n",
    )
    .unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut dirs = BTreeSet::new();
    dirs.insert(String::new());
    let locks = lock_files(&root, &dirs);
    assert_eq!(locks.len(), 1);
    assert!(locks[0].supported_version);
    assert_eq!(locks[0].packages[0].name, "demo");
    assert_eq!(locks[0].packages[0].dependencies, ["serde"]);
}

#[test]
fn a_config_search_past_the_depth_bound_withholds_the_model() {
    let dir = scratch("cargo-config-depth");
    let nested = dir.join(format!("crates/{}", "d/".repeat(130)));
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("file"), "").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    assert!(overrides(&root, &[], &mut Vec::new()).all.is_some());
}

#[cfg(unix)]
#[test]
fn a_config_symlink_withholds_the_model_without_following_it() {
    let dir = scratch("cargo-config-symlink");
    fs::create_dir_all(dir.join("crates")).unwrap();
    fs::write(dir.join("crates/file"), "").unwrap();
    std::os::unix::fs::symlink("/does-not-exist", dir.join("crates/.cargo")).unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    assert!(overrides(&root, &[], &mut Vec::new()).all.is_some());
}

#[test]
fn manifest_strings_escapes_and_unrelated_tables_do_not_hide_or_invent_overrides() {
    let text = r#"
[package]
description = """
[patch]
"""
[package.metadata.tools]
patch = true
[patch.crates-io]
"ser\u0064e" = { path = "../x" }
alias = { package = "to\u006bio", path = "../y" }
"#;
    let found = manifest_overrides::parse("Cargo.toml", text).unwrap();
    assert!(found.all.is_none());
    assert_eq!(found.packages["serde"].line, 9);
    assert_eq!(found.packages["tokio"].line, 10);
    assert!(found.packages["serde"].excerpt.contains("ser\\u0064e"));
    let literal = "[package]\ndescription = '''\n[patch]\n'''\n";
    let found = manifest_overrides::parse("Cargo.toml", literal).unwrap();
    assert!(found.all.is_none() && found.packages.is_empty());
}

#[test]
fn invalid_ancestor_config_is_a_gap_and_unrelated_config_only_withholds() {
    let dir = scratch("cargo-config-scopes");
    fs::create_dir_all(dir.join("app/.cargo")).unwrap();
    fs::create_dir_all(dir.join("other/.cargo")).unwrap();
    fs::write(dir.join("app/.cargo/config.toml"), "[source\n").unwrap();
    fs::write(dir.join("other/.cargo/config.toml"), "[patch\n").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut problems = Vec::new();
    let found = overrides(&root, &["app/Cargo.toml".to_owned()], &mut problems);
    assert!(found.all.is_some());
    assert_eq!(problems.len(), 2);
    assert_eq!(problems[0].file, "app/.cargo/config.toml");
    assert_eq!(problems[1].file, "app/Cargo.toml");
}
