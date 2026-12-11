// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! End-to-end scope soundness controls for root standalone manifests alongside child parts
//! (Item 3) and repository-relative `ChildScan` scope enforcement + Eval receipts (Item 4).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::tests::frame;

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
        "archkeel-r2-scope-{name}-{}-{}",
        std::process::id(),
        archkeel_collect::steps()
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

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for &(rel, body) in files {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, body).unwrap();
    }
}

fn system_parts(frame: &Value) -> Vec<&str> {
    frame["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["part"].as_str().unwrap())
        .collect()
}

fn cycle_root_contract(id: &str) -> String {
    json!({
        "schema": "archkeel-contract-6",
        "id": id,
        "responsibilities": ["Own workspace root."],
        "rules": [
            {
                "id": "MOD-CYCLES",
                "kind": "no_component_cycles",
                "level": "module",
                "rationale": "No module cycles.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect"
            },
            {
                "id": "COMP-CYCLES",
                "kind": "no_component_cycles",
                "level": "component",
                "rationale": "No component cycles.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect"
            }
        ]
    })
    .to_string()
}

/// Counter-example (Item 3): root with `pyproject.toml` and `src/rootapp/` (cycle or `eval()`),
/// without `scan` or `archkeel.toml`, beside a clean child part `sub/` MUST scan both parts in
/// `--system` and report FAIL (never silently drop root for a false PASS).
#[test]
fn root_standalone_manifest_beside_child_part_is_never_dropped() {
    for (label, bad_py, expected_rule) in [
        (
            "cycle",
            "import rootapp.a\n\ndef fb():\n    return rootapp.a.fa()\n",
            "MOD-CYCLES",
        ),
        (
            "eval",
            "def fb():\n    return eval(\"1\")\n",
            "WINDOWS-ACCEPTED",
        ),
    ] {
        let root = empty_repo(&format!("root-manifest-{label}"));
        let sub_node = json!({
            "schema": "archkeel-contract-6",
            "id": "sub",
            "responsibilities": ["Own sub."],
            "scan": {"language": "python", "roots": ["sub/src"], "namespace": "subpkg"}
        })
        .to_string();
        write_files(
            &root,
            &[
                ("docs/target.md", "# Target\n"),
                (".archkeel.json", &cycle_root_contract("rootapp")),
                ("pyproject.toml", "[project]\nname = \"rootapp\"\n"),
                ("src/rootapp/__init__.py", ""),
                (
                    "src/rootapp/a.py",
                    "import rootapp.b\n\ndef fa():\n    return rootapp.b.fb()\n",
                ),
                ("src/rootapp/b.py", bad_py),
                ("sub/.archkeel.json", &sub_node),
                ("sub/src/subpkg/__init__.py", ""),
                ("sub/src/subpkg/ok.py", "def ok():\n    return 1\n"),
            ],
        );
        commit_all(&root);
        let asked = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": root.to_str().unwrap(),
            "config_optional": true,
            "system": true
        });
        let (result, _) = frame(&asked);
        assert_eq!(result["status"], "FAIL", "{label}: {result}");
        assert_eq!(
            result["rules"][expected_rule][1], "FAIL",
            "{label}: {result}"
        );
        assert_eq!(system_parts(&result), ["rootapp", "sub"], "{label}");
    }
}

/// Positive control (Item 3): ArchKeel-shaped container root (`pyproject.toml` whose package is
/// `src/archkeel`, owned by child part `src/archkeel`) does NOT duplicate root as a part.
#[test]
fn container_root_whose_package_is_owned_by_child_part_is_not_duplicated() {
    let root = empty_repo("container-root-archkeel-shape");
    let child_node = json!({
        "schema": "archkeel-contract-6",
        "id": "shell",
        "responsibilities": ["Own shell."],
        "scan": {"language": "python", "roots": ["src/archkeel"], "namespace": "archkeel"}
    })
    .to_string();
    write_files(
        &root,
        &[
            ("docs/target.md", "# Target\n"),
            (".archkeel.json", &cycle_root_contract("workspace")),
            ("pyproject.toml", "[project]\nname = \"archkeel\"\n"),
            ("src/archkeel/.archkeel.json", &child_node),
            ("src/archkeel/__init__.py", ""),
            ("src/archkeel/cli.py", "def main():\n    return 0\n"),
        ],
    );
    commit_all(&root);
    let asked = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config_optional": true,
        "system": true
    });
    let (result, _) = frame(&asked);
    assert_eq!(result["status"], "PASS", "{result}");
    assert_eq!(system_parts(&result), ["shell"]);
}

/// Negative control (Item 3): partial overlap between root standalone packages and child parts
/// (`src/archkeel` owned by child part, `src/extra` not) is refused explicitly.
#[test]
fn root_standalone_manifest_with_partial_child_overlap_is_refused() {
    let root = empty_repo("partial-root-overlap");
    let child_node = json!({
        "schema": "archkeel-contract-6",
        "id": "shell",
        "responsibilities": ["Own shell."],
        "scan": {"language": "python", "roots": ["src/archkeel"], "namespace": "archkeel"}
    })
    .to_string();
    write_files(
        &root,
        &[
            ("docs/target.md", "# Target\n"),
            (".archkeel.json", &cycle_root_contract("workspace")),
            ("pyproject.toml", "[project]\nname = \"workspace\"\n"),
            ("src/archkeel/.archkeel.json", &child_node),
            ("src/archkeel/__init__.py", ""),
            ("src/archkeel/cli.py", "def main():\n    return 0\n"),
            ("src/extra/__init__.py", ""),
            ("src/extra/mod_a.py", "def x():\n    return 1\n"),
        ],
    );
    commit_all(&root);
    let asked = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config_optional": true,
        "system": true
    });
    let (result, names_gap) = frame(&asked);
    assert!(names_gap, "{result}");
    assert_eq!(result["outcome"], "refused", "{result}");
    let reason = result["reason"].as_str().unwrap();
    assert!(
        reason.contains("partially overlaps") && reason.contains("explicit scan"),
        "{reason}"
    );
}

/// Controls (Item 4):
/// 1. `child/.archkeel.json` with `"roots": ["src"]` (outside `child/`) is refused explicitly.
/// 2. `child/.archkeel.json` with `"roots": ["child/src"]` PASSES when clean and FAILS on a real
///    violation inside `child/src/` (no false UNKNOWN from `directory_scanned`).
/// 3. An unscanned sibling component `other/` outside `roots` STILL returns UNKNOWN (never PASS).
#[test]
fn child_scan_repo_relative_scope_and_receipt_controls() {
    // 1. Negative control: out-of-part root `"src"` in `child/.archkeel.json` -> refused explicitly.
    let bad = empty_repo("child-scan-outside");
    let bad_child = json!({
        "schema": "archkeel-contract-6",
        "id": "child",
        "responsibilities": ["Own child."],
        "scan": {"language": "python", "roots": ["src"], "namespace": "c"}
    })
    .to_string();
    write_files(
        &bad,
        &[
            ("docs/target.md", "# Target\n"),
            (".archkeel.json", &cycle_root_contract("workspace")),
            ("child/.archkeel.json", &bad_child),
            ("src/c/__init__.py", ""),
            ("src/c/ok.py", "def ok():\n    return 1\n"),
        ],
    );
    commit_all(&bad);
    let (bad_res, bad_gap) = frame(&json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": bad.to_str().unwrap(),
        "config_optional": true,
        "system": true
    }));
    assert!(bad_gap, "{bad_res}");
    assert_eq!(bad_res["outcome"], "refused", "{bad_res}");
    assert!(
        bad_res["reason"].as_str().unwrap().contains("scan.roots")
            && bad_res["reason"].as_str().unwrap().contains("child/"),
        "{bad_res}"
    );

    // 2. Positive control: `child/.archkeel.json` with `"roots": ["child/src"]` -> PASS when clean.
    let good = empty_repo("child-scan-subdir");
    let good_child = json!({
        "schema": "archkeel-contract-6",
        "id": "child",
        "responsibilities": ["Own child."],
        "scan": {"language": "python", "roots": ["child/src"], "namespace": "c"}
    })
    .to_string();
    write_files(
        &good,
        &[
            ("docs/target.md", "# Target\n"),
            (".archkeel.json", &cycle_root_contract("workspace")),
            ("child/.archkeel.json", &good_child),
            ("child/src/c/__init__.py", ""),
            ("child/src/c/ok.py", "def ok():\n    return 1\n"),
        ],
    );
    commit_all(&good);
    let (pass_res, _) = frame(&json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": good.to_str().unwrap(),
        "config_optional": true,
        "system": true
    }));
    assert_eq!(pass_res["status"], "PASS", "{pass_res}");

    // 2b. Violation inside `child/src/` -> FAIL.
    fs::write(
        good.join("child/src/c/ok.py"),
        "def ok():\n    return eval(\"1\")\n",
    )
    .unwrap();
    let (fail_res, _) = frame(&json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": good.to_str().unwrap(),
        "config_optional": true,
        "system": true
    }));
    assert_eq!(fail_res["status"], "FAIL", "{fail_res}");
    assert_eq!(
        fail_res["rules"]["WINDOWS-ACCEPTED"][1], "FAIL",
        "{fail_res}"
    );

    // 3. Unscanned sibling `other/` (no `scan`, outside `child/src`) -> STILL UNKNOWN (never PASS).
    fs::write(good.join("child/src/c/ok.py"), "def ok():\n    return 1\n").unwrap();
    let sibling = json!({
        "schema": "archkeel-contract-6",
        "id": "other",
        "responsibilities": ["Own other."]
    })
    .to_string();
    write_files(
        &good,
        &[
            ("other/.archkeel.json", &sibling),
            ("other/x.py", "def x():\n    return 1\n"),
        ],
    );
    let (unk_res, _) = frame(&json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": good.to_str().unwrap(),
        "config_optional": true,
        "system": true
    }));
    assert_eq!(unk_res["status"], "UNKNOWN", "{unk_res}");
    assert_eq!(unk_res["rules"]["COMP-CYCLES"][1], "UNKNOWN", "{unk_res}");
}
