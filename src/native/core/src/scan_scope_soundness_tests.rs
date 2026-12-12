// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Scope and configuration soundness counter-examples (P0-1, P0-2, NEW-5721-01):
//! - A root component declaring `scan` or holding a configured root `archkeel.toml` is never
//!   silently dropped when child parts exist (`--system` catches root cycles and `eval()` windows).
//! - An `archkeel.toml` that narrows or contradicts `.archkeel.json` `scan` is explicitly refused
//!   (OD-4) on optional-config, explicit `--config`, and `--system` runs.
//! - A container tree (`U-two-parts`) with no configured parts refuses with `"holds no part"`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::tests::{fixture_repository, frame};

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
        "archkeel-scope-soundness-{name}-{}-{}",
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

#[derive(Clone, Copy)]
enum RootDefect {
    Clean,
    Cycle,
    EvalWindow,
}

/// Build a repository where the root component owns Python code (via `.archkeel.json` `scan` or
/// root `archkeel.toml`) alongside a clean child part `child/`.
fn root_and_child_repo(name: &str, declare_root_scan: bool, defect: RootDefect) -> TempRepo {
    let root = empty_repo(name);
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/target.md"), "# Target\n").unwrap();

    let mut root_contract = json!({
        "schema": "archkeel-contract-6",
        "id": "rootapp",
        "responsibilities": ["Own rootapp modules and hold child."],
        "rules": [
            {
                "id": "MOD-CYCLES",
                "kind": "no_component_cycles",
                "level": "module",
                "rationale": "No module cycles.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect"
            }
        ]
    });
    if declare_root_scan {
        root_contract["scan"] = json!({
            "language": "python",
            "roots": ["root_src"],
            "namespace": "rootpkg"
        });
    } else {
        fs::write(
            root.join("archkeel.toml"),
            "[scan]\nlanguage = \"python\"\nroots = [\"root_src\"]\nnamespace = \"rootpkg\"\n",
        )
        .unwrap();
    }
    fs::write(root.join(".archkeel.json"), root_contract.to_string()).unwrap();

    fs::create_dir_all(root.join("root_src/rootpkg")).unwrap();
    fs::write(root.join("root_src/rootpkg/__init__.py"), "").unwrap();
    fs::write(
        root.join("root_src/rootpkg/a.py"),
        "import rootpkg.b\n\ndef fa():\n    return rootpkg.b.fb()\n",
    )
    .unwrap();
    let b_py = match defect {
        RootDefect::Clean => "def fb():\n    return 1\n",
        RootDefect::Cycle => "import rootpkg.a\n\ndef fb():\n    return rootpkg.a.fa()\n",
        RootDefect::EvalWindow => "def fb():\n    return eval(\"1\")\n",
    };
    fs::write(root.join("root_src/rootpkg/b.py"), b_py).unwrap();

    // Clean child part with its own `archkeel.toml`.
    fs::create_dir_all(root.join("child/src/c")).unwrap();
    fs::write(
        root.join("child/src/c/.archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "child",
            "responsibilities": ["Own child modules."],
            "modules": ["c.ok"]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        root.join("child/src/c/archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"child/src\"]\nnamespace = \"c\"\n",
    )
    .unwrap();
    fs::write(root.join("child/src/c/__init__.py"), "").unwrap();
    fs::write(root.join("child/src/c/ok.py"), "def ok():\n    return 1\n").unwrap();

    commit_all(&root);
    root
}

fn system_parts(frame: &Value) -> Vec<&str> {
    frame["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["part"].as_str().unwrap())
        .collect()
}

/// Counter-example P0-1: a root component declaring `scan` (or holding a real root `archkeel.toml`)
/// with a real Python cycle or `eval()` window alongside a clean child part MUST be scanned in
/// `--system` and report FAIL (never silently dropped for a false PASS).
#[test]
fn system_never_drops_root_part_beside_child_parts() {
    for (label, declare_root_scan) in [("contract-scan", true), ("root-toml", false)] {
        // 1. Root Python cycle -> FAIL.
        let cycle_repo = root_and_child_repo(
            &format!("p01-cycle-{label}"),
            declare_root_scan,
            RootDefect::Cycle,
        );
        let asked = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": cycle_repo.to_str().unwrap(),
            "config_optional": true,
            "system": true
        });
        let (result, _) = frame(&asked);
        assert_eq!(result["status"], "FAIL", "{label}: {result}");
        assert_eq!(
            result["rules"]["MOD-CYCLES"][1], "FAIL",
            "{label}: {result}"
        );
        assert_eq!(system_parts(&result), ["rootapp", "child"], "{label}");

        // 2. Root Python `eval()` window -> FAIL (`WINDOWS-ACCEPTED`).
        let window_repo = root_and_child_repo(
            &format!("p01-eval-{label}"),
            declare_root_scan,
            RootDefect::EvalWindow,
        );
        let asked_win = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": window_repo.to_str().unwrap(),
            "config_optional": true,
            "system": true
        });
        let (win_result, _) = frame(&asked_win);
        assert_eq!(win_result["status"], "FAIL", "{label}: {win_result}");
        assert_eq!(
            win_result["rules"]["WINDOWS-ACCEPTED"][1], "FAIL",
            "{label}: {win_result}"
        );
        assert_eq!(system_parts(&win_result), ["rootapp", "child"], "{label}");

        // 3. Positive control: clean root + clean child -> both scanned and PASS.
        let clean = root_and_child_repo(
            &format!("p01-clean-{label}"),
            declare_root_scan,
            RootDefect::Clean,
        );
        let asked_clean = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": clean.to_str().unwrap(),
            "config_optional": true,
            "system": true
        });
        let (clean_result, _) = frame(&asked_clean);
        assert_eq!(clean_result["status"], "PASS", "{label}: {clean_result}");
        assert_eq!(system_parts(&clean_result), ["rootapp", "child"], "{label}");
    }
}

fn narrow_scope_cycle_repo(name: &str) -> TempRepo {
    let root = empty_repo(name);
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/target.md"), "# Target\n").unwrap();
    fs::write(
        root.join(".archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "app",
            "responsibilities": ["Own app modules."],
            "scan": {
                "language": "python",
                "roots": ["src"],
                "namespace": "app"
            },
            "rules": [
                {
                    "id": "MOD-CYCLES",
                    "kind": "no_component_cycles",
                    "level": "module",
                    "rationale": "No module cycles.",
                    "provenance": ["docs/target.md"],
                    "decided_by": "architect"
                }
            ]
        })
        .to_string(),
    )
    .unwrap();
    fs::create_dir_all(root.join("src/app/clean")).unwrap();
    fs::create_dir_all(root.join("src/app/dirty")).unwrap();
    fs::write(root.join("src/app/__init__.py"), "").unwrap();
    fs::write(root.join("src/app/clean/__init__.py"), "").unwrap();
    fs::write(
        root.join("src/app/clean/ok.py"),
        "def ok():\n    return 1\n",
    )
    .unwrap();
    fs::write(root.join("src/app/dirty/__init__.py"), "").unwrap();
    fs::write(
        root.join("src/app/dirty/a.py"),
        "import app.dirty.b\n\ndef fa():\n    return app.dirty.b.fb()\n",
    )
    .unwrap();
    fs::write(
        root.join("src/app/dirty/b.py"),
        "import app.dirty.a\n\ndef fb():\n    return app.dirty.a.fa()\n",
    )
    .unwrap();
    // Hostile TOML narrows `roots` to `src/app/clean` to hide the cycle in `src/app/dirty`.
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"src/app/clean\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    commit_all(&root);
    root
}

/// Counter-example P0-2 (OD-4): an `archkeel.toml` that narrows `roots` below `.archkeel.json`'s
/// declared `scan` (hiding a real Python cycle) MUST be refused explicitly on optional-config,
/// explicit `--config`, and `--system` runs (never a false PASS).
#[test]
fn toml_narrowing_contract_scan_roots_is_refused_never_false_pass() {
    let root = narrow_scope_cycle_repo("p02-narrow-roots");

    for (label, asked) in [
        (
            "optional-single",
            json!({
                "protocol": "archkeel-core-scan-2",
                "mode": "verification",
                "root": root.to_str().unwrap(),
                "config": "archkeel.toml",
                "config_optional": true
            }),
        ),
        (
            "explicit-single",
            json!({
                "protocol": "archkeel-core-scan-2",
                "mode": "verification",
                "root": root.to_str().unwrap(),
                "config": "archkeel.toml",
                "config_optional": false
            }),
        ),
        (
            "system",
            json!({
                "protocol": "archkeel-core-scan-2",
                "mode": "verification",
                "root": root.to_str().unwrap(),
                "config": "archkeel.toml",
                "system": true
            }),
        ),
    ] {
        let (result, names_gap) = frame(&asked);
        assert!(names_gap, "{label}: {result}");
        assert_eq!(result["outcome"], "refused", "{label}: {result}");
        let reason = result["reason"].as_str().unwrap();
        assert!(
            reason.contains("scan.roots") && reason.contains("conflicts with .archkeel.json"),
            "{label}: {reason}"
        );
    }

    // Positive control: technical-only TOML inherits contract scope and catches the real cycle.
    fs::write(root.join("archkeel.toml"), "[scan]\npython = \"3.11\"\n").unwrap();
    for config_optional in [true, false] {
        let asked = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": root.to_str().unwrap(),
            "config": "archkeel.toml",
            "config_optional": config_optional
        });
        let (result, _) = frame(&asked);
        assert_eq!(result["status"], "FAIL", "opt={config_optional}: {result}");
        assert_eq!(
            result["rules"]["MOD-CYCLES"][1], "FAIL",
            "opt={config_optional}: {result}"
        );
    }
}

/// Regression test for NEW-5721-01: a multi-part container tree (`U-two-parts`) with all part
/// configs removed and only a bare `[scan]` root placeholder (or no `archkeel.toml` at all,
/// despite a tool-only root `pyproject.toml`) refuses with `"holds no part"`.
#[test]
fn u_two_parts_without_parts_refuses_with_holds_no_part() {
    let root = fixture_repository("opt-no-parts", "U-two-parts");
    fs::remove_file(root.join("alpha/src/a/archkeel.toml")).unwrap();
    fs::remove_file(root.join("beta/src/b/archkeel.toml")).unwrap();

    // Case 1: bare `[scan]\n` stub at root (exact scenario of test_cli_system_run.py).
    fs::write(root.join("archkeel.toml"), "[scan]\n").unwrap();
    let asked_stub = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config": "archkeel.toml",
        "system": true
    });
    let (res_stub, names_gap) = frame(&asked_stub);
    assert!(names_gap);
    assert_eq!(res_stub["outcome"], "refused", "{res_stub}");
    assert!(
        res_stub["reason"]
            .as_str()
            .unwrap()
            .contains("holds no part"),
        "{res_stub}"
    );

    // Case 2: no `archkeel.toml` anywhere; root `pyproject.toml` has no Python packages.
    fs::remove_file(root.join("archkeel.toml")).unwrap();
    let asked_none = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config_optional": true,
        "system": true
    });
    let (res_none, names_gap) = frame(&asked_none);
    assert!(names_gap);
    assert_eq!(res_none["outcome"], "refused", "{res_none}");
    assert!(
        res_none["reason"]
            .as_str()
            .unwrap()
            .contains("holds no part"),
        "{res_none}"
    );
}

/// Counter-example (OD-4): a child component declaring `scan` in its child `.archkeel.json` MUST
/// refuse a conflicting child `archkeel.toml` (never silently narrow scope for a false PASS), while
/// a technical-only child `archkeel.toml` inherits the child's declared `scan` and catches the cycle.
#[test]
fn child_declared_scan_refuses_conflicting_child_toml() {
    let root = empty_repo("child-scan-conflict");
    for dir in ["docs", "child/src/c/clean", "child/src/c/dirty"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let root_node = json!({
        "schema": "archkeel-contract-6", "id": "workspace", "responsibilities": ["Hold child."],
        "rules": [{"id": "MOD-CYCLES", "kind": "no_component_cycles", "level": "module",
            "rationale": "No cycles.", "provenance": ["docs/target.md"], "decided_by": "architect"}]
    });
    let child_node = json!({
        "schema": "archkeel-contract-6", "id": "child", "responsibilities": ["Own child."],
        "scan": {"language": "python", "roots": ["child/src"], "namespace": "c"}
    });
    for (rel, body) in [
        ("docs/target.md", "# Target\n"),
        (".archkeel.json", &root_node.to_string()),
        ("child/.archkeel.json", &child_node.to_string()),
        ("child/src/c/__init__.py", ""),
        ("child/src/c/clean/__init__.py", ""),
        ("child/src/c/clean/ok.py", "def ok():\n    return 1\n"),
        ("child/src/c/dirty/__init__.py", ""),
        (
            "child/src/c/dirty/a.py",
            "import c.dirty.b\ndef fa(): return c.dirty.b.fb()\n",
        ),
        (
            "child/src/c/dirty/b.py",
            "import c.dirty.a\ndef fb(): return c.dirty.a.fa()\n",
        ),
        (
            "child/archkeel.toml",
            "[scan]\nlanguage = \"python\"\nroots = [\"child/src/c/clean\"]\nnamespace = \"c\"\n",
        ),
    ] {
        fs::write(root.join(rel), body).unwrap();
    }
    commit_all(&root);

    let root_str = root.to_str().unwrap();
    for (label, asked) in [
        (
            "system",
            json!({"protocol": "archkeel-core-scan-2", "mode": "verification", "root": root_str, "config_optional": true, "system": true}),
        ),
        (
            "explicit-child",
            json!({"protocol": "archkeel-core-scan-2", "mode": "verification", "root": root_str, "config": "child/archkeel.toml", "config_optional": false}),
        ),
    ] {
        let (result, names_gap) = frame(&asked);
        assert!(names_gap, "{label}: {result}");
        assert_eq!(result["outcome"], "refused", "{label}: {result}");
        let reason = result["reason"].as_str().unwrap();
        assert!(
            reason.contains("scan.roots") && reason.contains("conflicts with .archkeel.json"),
            "{label}: {reason}"
        );
    }

    // Positive control: technical-only child TOML inherits child `scan` and catches the real cycle.
    fs::write(
        root.join("child/archkeel.toml"),
        "[scan]\npython = \"3.11\"\n",
    )
    .unwrap();
    let asked_tech = json!({"protocol": "archkeel-core-scan-2", "mode": "verification", "root": root_str, "config_optional": true, "system": true});
    let (tech_result, _) = frame(&asked_tech);
    assert_eq!(tech_result["status"], "FAIL", "{tech_result}");
    assert_eq!(
        tech_result["rules"]["MOD-CYCLES"][1], "FAIL",
        "{tech_result}"
    );
}

#[path = "scan_scope_external_type_tests.rs"]
mod external_type_tests;
