// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Regression tests for #3313: directory contract walks skip only proven `CACHEDIR.TAG`
//! directories (AD-432) and never hide nodes behind `.venv` names, `pyvenv.cfg`, or invalid tags.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::tests::frame;

const CACHE_TAG: &str = "CACHEDIR.TAG";
const CACHE_SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55";

struct TempRepo(PathBuf);

impl std::ops::Deref for TempRepo {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn empty_repo(name: &str) -> TempRepo {
    let dir = std::env::temp_dir().join(format!(
        "archkeel-cache-tag-{name}-{}-{}",
        std::process::id(),
        archkeel_runner::steps()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    TempRepo(fs::canonicalize(&dir).unwrap())
}

fn commit_all(root: &Path) {
    let git = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    for args in [
        &["init", "-q"][..],
        &["add", "-A"][..],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "init",
        ][..],
    ] {
        assert!(std::process::Command::new(git)
            .args(args)
            .current_dir(root)
            .status()
            .unwrap()
            .success());
    }
}

fn broken_sm2_node(id: &str) -> String {
    json!({
        "schema": "archkeel-contract-6",
        "id": id,
        "responsibilities": ["Broken fixture node."],
        "requires": [{
            "component": "native-core",
            "rationale": "Unresolvable installed-package reference.",
            "through": []
        }]
    })
    .to_string()
}

fn python_repo(name: &str) -> TempRepo {
    let root = empty_repo(name);
    fs::create_dir_all(root.join("datamimic_ee")).unwrap();
    fs::write(root.join("datamimic_ee/__init__.py"), "").unwrap();
    fs::write(root.join("datamimic_ee/api.py"), "VALUE = 1\n").unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"datamimic_ee\"]\nnamespace = \"datamimic_ee\"\n",
    )
    .unwrap();
    fs::write(
        root.join(".archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "datamimic",
            "responsibilities": ["Hold the Python package."],
            "rules": []
        })
        .to_string(),
    )
    .unwrap();
    root
}

fn scan(root: &Path) -> Value {
    let asked = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config": "archkeel.toml"
    });
    frame(&asked).0
}

#[test]
fn proven_cache_tag_in_dot_venv_skips_installed_package_contracts() {
    let root = python_repo("proven-venv");
    let venv_node = root.join(".venv/lib/python3.11/site-packages/archkeel/exchange");
    fs::create_dir_all(&venv_node).unwrap();
    fs::write(root.join(".venv").join(CACHE_TAG), CACHE_SIGNATURE).unwrap();
    fs::write(
        venv_node.join(".archkeel.json"),
        broken_sm2_node("shell-exchange"),
    )
    .unwrap();
    commit_all(&root);

    let result = scan(&root);
    assert_eq!(result["outcome"], "completed", "{result}");
}

#[test]
fn invalid_missing_or_fake_markers_never_hide_broken_contracts() {
    enum Marker {
        None,
        EmptyTag,
        WrongTag,
        SymlinkTag,
        EmptyPyvenv,
    }

    let cases = [
        ("empty-tag", ".venv", Marker::EmptyTag, "shell-exchange"),
        ("wrong-tag", ".venv", Marker::WrongTag, "shell-exchange"),
        ("symlink-tag", ".venv", Marker::SymlinkTag, "shell-exchange"),
        ("untagged-venv", ".venv", Marker::None, "shell-exchange"),
        (
            "empty-pyvenv",
            ".venv",
            Marker::EmptyPyvenv,
            "shell-exchange",
        ),
        (
            "inside-roots",
            "datamimic_ee/sub",
            Marker::None,
            "bad-inside",
        ),
    ];

    for (label, target_dir, marker, id) in cases {
        let root = python_repo(&format!("refuse-{label}"));
        let dir = root.join(target_dir);
        let node_dir = if target_dir == ".venv" {
            dir.join("lib/python3.11/site-packages/archkeel/exchange")
        } else {
            dir.clone()
        };
        fs::create_dir_all(&node_dir).unwrap();
        match marker {
            Marker::None => {}
            Marker::EmptyTag => fs::write(dir.join(CACHE_TAG), "").unwrap(),
            Marker::WrongTag => fs::write(dir.join(CACHE_TAG), "Signature: 0000\n").unwrap(),
            Marker::SymlinkTag => {
                #[cfg(unix)]
                {
                    let real = root.join("real.tag");
                    fs::write(&real, CACHE_SIGNATURE).unwrap();
                    std::os::unix::fs::symlink(real, dir.join(CACHE_TAG)).unwrap();
                }
                #[cfg(not(unix))]
                fs::write(dir.join(CACHE_TAG), "Signature: 0000\n").unwrap();
            }
            Marker::EmptyPyvenv => fs::write(dir.join("pyvenv.cfg"), "").unwrap(),
        }
        fs::write(node_dir.join(".archkeel.json"), broken_sm2_node(id)).unwrap();
        commit_all(&root);

        let result = scan(&root);
        assert_eq!(result["outcome"], "refused", "{label}: {result}");
        let reason = result["reason"].as_str().unwrap_or_default();
        assert!(
            reason.contains(id) && reason.contains("native-core"),
            "{label}: {reason}"
        );
    }
}
