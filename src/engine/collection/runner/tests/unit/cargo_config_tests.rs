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
    let problems = unread_configs(&root, &["crates/app/Cargo.toml".to_owned()]);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].file, "crates/app/.cargo/config.toml");
    assert!(problems[0].reason.contains("Cannot read"));
}

#[test]
fn manifest_patch_and_replace_are_detected_without_toml_parsing() {
    let mut found = CargoOverrides::default();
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
    manifest_overrides::scan("Cargo.toml", text, &mut found);
    assert_eq!(found.packages["serde"].line, 7);
    assert_eq!(found.packages["real_pkg"].line, 8);
    assert_eq!(found.packages["rand"].line, 11);
    assert!(found.all.is_none());
}

#[test]
fn quoted_url_patch_and_replace_with_hash_and_dot_are_detected() {
    let mut found = CargoOverrides::default();
    let text = r#"
[patch."https://github.com/org/repo"]
foo = { path = "../foo" }

[patch."https://github.com/org/repo".serde]
path = "../serde"

[replace]
"https://github.com/org/repo#tokio:1.0.0" = { git = "https://example.com/tokio" }
"#;
    manifest_overrides::scan("Cargo.toml", text, &mut found);
    assert!(found.packages.contains_key("foo"), "{:?}", found.packages);
    assert!(found.packages.contains_key("serde"), "{:?}", found.packages);
    assert!(found.packages.contains_key("tokio"), "{:?}", found.packages);
    assert!(found.all.is_none());
}

#[test]
fn multiline_inline_table_and_dotted_patch_package_are_detected() {
    let mut found = CargoOverrides::default();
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
    manifest_overrides::scan("Cargo.toml", text, &mut found);
    assert!(
        found.packages.contains_key("real_serde"),
        "{:?}",
        found.packages
    );
    assert!(
        found.packages.contains_key("real_other"),
        "{:?}",
        found.packages
    );
    assert!(found.all.is_none());
}

#[test]
fn ambiguous_patch_or_unreadable_manifest_withholds_all_proofs() {
    let mut found = CargoOverrides::default();
    manifest_overrides::scan(
        "Cargo.toml",
        "[patch.crates-io]\nalias = {\n  path = \"../evil\"\n",
        &mut found,
    );
    assert!(found.all.is_some());

    let dir = scratch("cargo-manifest-unreadable");
    fs::write(dir.join("Cargo.toml"), [0xff, 0xfe]).unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    assert!(overrides(&root, &["Cargo.toml".to_owned()]).all.is_some());
    assert!(overrides(&root, &["missing/Cargo.toml".to_owned()])
        .all
        .is_some());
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
    let state = cargo.snapshot_for_roots(&root, &["app".to_owned()]);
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
        "[source.crates-io]\nreplace-with = \"mirror\"\n",
    )
    .unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let found = overrides(&root, &[]);
    assert!(found.all.is_some());
    assert_eq!(found.all.unwrap().rel, ".cargo/config.toml");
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
    assert!(overrides(&root, &[]).all.is_some());
}

#[cfg(unix)]
#[test]
fn a_config_symlink_withholds_the_model_without_following_it() {
    let dir = scratch("cargo-config-symlink");
    fs::create_dir_all(dir.join("crates")).unwrap();
    fs::write(dir.join("crates/file"), "").unwrap();
    std::os::unix::fs::symlink("/does-not-exist", dir.join("crates/.cargo")).unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    assert!(overrides(&root, &[]).all.is_some());
}
