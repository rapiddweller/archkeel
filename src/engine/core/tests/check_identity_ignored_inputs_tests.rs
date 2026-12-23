// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A stored identity is stale after a change or creation of a Git-ignored extra input that a
//! producer declares (#3005, #3013).

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use serde_json::json;
use support::{commit, git_cmd, run_check_identity, seed_base_store, seed_rust_repo, TempDir};

fn commit_ignoring(r: &Path, ignored: &str) -> Result<(), Box<dyn Error>> {
    fs::write(r.join(".gitignore"), format!("{ignored}\n"))?;
    git_cmd(r, &["rm", "-q", "--cached", "--ignore-unmatch", ignored])?;
    commit(r, "ignore")
}

fn seed_dart_repo(r: &Path) -> Result<(), Box<dyn Error>> {
    seed_rust_repo(r)?;
    fs::remove_file(r.join("Cargo.toml"))?;
    fs::remove_file(r.join("Cargo.lock"))?;
    fs::create_dir_all(r.join("lib"))?;
    fs::write(r.join("pubspec.yaml"), "name: app\n")?;
    fs::write(r.join("lib/app.dart"), "int f() => 1;\n")?;
    fs::write(
        r.join("archkeel.toml"),
        "[scan]\nlanguage = \"dart\"\nroots = [\"lib\"]\nnamespace = \"app\"\n",
    )?;
    Ok(())
}

/// Commit the seed with `ignored` in `.gitignore`, then change the ignored `path` (or create it
/// when `absent`), and report if the stored identity stays current.
fn stays_current(
    seed: fn(&Path) -> Result<(), Box<dyn Error>>,
    ignored: &str,
    path: &str,
    absent: bool,
) -> Result<bool, Box<dyn Error>> {
    let repo = TempDir::new("ignored")?;
    let cache = TempDir::new("ignored-cache")?;
    let r = repo.path();
    seed(r)?;
    commit_ignoring(r, ignored)?;
    let file = r.join(path);
    if absent {
        let _ = fs::remove_file(&file);
    } else {
        fs::create_dir_all(file.parent().ok_or("no parent")?)?;
        fs::write(&file, "{\"configVersion\":2,\"packages\":[]}\n")?;
    }
    let mut request = json!({"root": r, "config": "archkeel.toml", "cache_root": cache.path()});
    let stored = run_check_identity(&request, false)?;
    seed_base_store(cache.path(), &stored, "none")?;
    request["expected_evidence_key"] = stored["evidence_key"].clone();
    request["expected_decision_key"] = stored["decision_key"].clone();
    assert_eq!(
        run_check_identity(&request, false)?["base_store"]["status"],
        "hit"
    );
    fs::create_dir_all(file.parent().ok_or("no parent")?)?;
    fs::write(
        &file,
        "{\"configVersion\":2,\"packages\":[{\"name\":\"app\"}]}\n",
    )?;
    let changed = run_check_identity(&request, false)?;
    let current = changed["matches_expected_evidence"] == json!(true);
    assert_eq!(changed["matches_expected_decision"], json!(current));
    assert_eq!(changed["base_store"]["status"] == "hit", current);
    Ok(current)
}

#[test]
fn ignored_cargo_lock_change_or_creation_makes_the_stored_identity_stale(
) -> Result<(), Box<dyn Error>> {
    for absent in [false, true] {
        assert!(!stays_current(
            seed_rust_repo,
            "Cargo.lock",
            "Cargo.lock",
            absent
        )?);
    }
    Ok(())
}

#[test]
fn ignored_dart_package_config_change_or_creation_makes_the_stored_identity_stale(
) -> Result<(), Box<dyn Error>> {
    let config = ".dart_tool/package_config.json";
    for absent in [false, true] {
        assert!(!stays_current(
            seed_dart_repo,
            ".dart_tool/",
            config,
            absent
        )?);
    }
    Ok(())
}

/// The remaining part of #3013 waits for an owner decision: an ignored file that no producer
/// names as an extra input stays outside the keys, also when a collector walk reads it.
#[test]
fn ignored_file_that_no_producer_names_keeps_the_stored_identity() -> Result<(), Box<dyn Error>> {
    for absent in [false, true] {
        assert!(stays_current(
            seed_dart_repo,
            "lib/gen.dart",
            "lib/gen.dart",
            absent
        )?);
    }
    Ok(())
}
