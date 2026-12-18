// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Integration tests for `archkeel-core scan --store`, covering hit/miss, C1, C4, and pre/post checks.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-core-pub-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(fs::canonicalize(&dir)?))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_cmd(root: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
    let bin = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "git"
    };
    let status = Command::new(bin).current_dir(root).args(args).status()?;
    if !status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(())
}

fn write_minimal_python_repo(root: &Path, max_lines: usize) -> Result<(), Box<dyn Error>> {
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"src\"]\nnamespace = \"app\"\npython = \"3.11\"\n",
    )?;
    fs::create_dir_all(root.join("src/app"))?;
    fs::write(root.join("src/app/__init__.py"), "")?;
    fs::write(
        root.join("src/app/core.py"),
        "def ok() -> int:\n    return 1\n",
    )?;
    fs::write(
        root.join(".archkeel.json"),
        serde_json::to_string_pretty(&json!({
            "schema": "archkeel-contract-6",
            "id": "demo",
            "decided_by": "architect",
            "responsibilities": [format!("Own core app ({max_lines})")],
            "forbidden_responsibilities": [],
            "modules": ["app", "app.core"],
            "rules": []
        }))?,
    )?;
    git_cmd(root, &["init", "-q"])?;
    git_cmd(root, &["add", "."])?;
    git_cmd(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    )?;
    Ok(())
}

fn run_scan_store(cache_root: &Path, req: &Value) -> Result<Value, Box<dyn Error>> {
    let bin = env!("CARGO_BIN_EXE_archkeel-core");
    let mut child = Command::new(bin)
        .args(["scan", "--store", cache_root.to_str().ok_or("utf8")?])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(serde_json::to_string(req)?.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(format!(
            "scan --store failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn run_check_identity(req: &Value) -> Result<Value, Box<dyn Error>> {
    let bin = env!("CARGO_BIN_EXE_archkeel-core");
    let mut child = Command::new(bin)
        .arg("check-identity")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(serde_json::to_string(req)?.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(format!("check-identity failed: {}", out.status).into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

#[test]
fn scan_store_publishes_verification_reuses_hit_and_preserves_evidence_on_rule_edit(
) -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("repo")?;
    let cache = TempDir::new("cache")?;
    write_minimal_python_repo(repo.path(), 500)?;

    let req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml",
        "system": false,
        "explorer": true,
        "topology": true
    });
    let built = run_scan_store(cache.path(), &req)?;
    assert_eq!(built["status"], "built");
    assert_eq!(built["artifact_kind"], "verification");
    assert_eq!(built["exit_code"], 3);
    let store_path = PathBuf::from(built["store_path"].as_str().ok_or("store_path")?);
    assert!(store_path.is_file());
    assert!(built["compiler_evidence_key"].as_str().is_some());

    // Second run with identical tree hits immediately via `probe_store`.
    let hit = run_scan_store(cache.path(), &req)?;
    assert_eq!(hit["status"], "hit");
    assert_eq!(hit["decision_key"], built["decision_key"]);
    assert_eq!(hit["exit_code"], 3);

    // Condition 4: rule-only edit changes decision_key without changing evidence_key or code_key.
    let before_id = run_check_identity(&json!({
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml",
        "cache_root": cache.path().to_str().ok_or("utf8")?,
    }))?;
    fs::write(
        repo.path().join(".archkeel.json"),
        serde_json::to_string_pretty(&json!({
            "schema": "archkeel-contract-6",
            "id": "demo",
            "decided_by": "architect",
            "responsibilities": ["Own core app (450)"],
            "forbidden_responsibilities": [],
            "modules": ["app", "app.core"],
            "rules": []
        }))?,
    )?;
    let after_id = run_check_identity(&json!({
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml",
        "cache_root": cache.path().to_str().ok_or("utf8")?,
    }))?;
    assert_eq!(after_id["evidence_key"], before_id["evidence_key"]);
    assert_eq!(after_id["code_key"], before_id["code_key"]);
    assert_ne!(after_id["decision_key"], before_id["decision_key"]);

    let rebuilt = run_scan_store(cache.path(), &req)?;
    assert_eq!(rebuilt["status"], "built");
    assert_eq!(rebuilt["evidence_key"], built["evidence_key"]);
    assert_ne!(rebuilt["decision_key"], built["decision_key"]);
    Ok(())
}

#[test]
fn scan_store_publishes_discovery_and_target_modes() -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("disc-tgt")?;
    let cache = TempDir::new("cache-dt")?;
    write_minimal_python_repo(repo.path(), 500)?;

    let disc_req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "discovery",
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml",
        "code_index": false,
        "explorer": true
    });
    let disc = run_scan_store(cache.path(), &disc_req)?;
    assert_eq!(disc["status"], "built");
    assert_eq!(disc["artifact_kind"], "discovery");
    assert!(PathBuf::from(disc["store_path"].as_str().ok_or("disc path")?).is_file());

    let tgt_req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "contract_v2",
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml"
    });
    let tgt = run_scan_store(cache.path(), &tgt_req)?;
    assert_eq!(tgt["status"], "built");
    assert_eq!(tgt["artifact_kind"], "target");
    assert!(PathBuf::from(tgt["store_path"].as_str().ok_or("tgt path")?).is_file());
    let tgt_hit = run_scan_store(cache.path(), &tgt_req)?;
    assert_eq!(tgt_hit["status"], "hit");

    // Target mode with `discover_root: true` from subdirectory resolves repository root first.
    let sub_tgt = run_scan_store(
        cache.path(),
        &json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "contract_v2",
            "root": repo.path().join("src/app").to_str().ok_or("utf8")?,
            "config": "archkeel.toml",
            "discover_root": true
        }),
    )?;
    assert_eq!(sub_tgt["status"], "hit");
    assert_eq!(sub_tgt["store_path"], tgt["store_path"]);
    Ok(())
}

#[test]
fn cache_inside_project_root_is_refused_by_cli() -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("inside-cache")?;
    write_minimal_python_repo(repo.path(), 500)?;
    let inside = repo.path().join(".cache");
    let req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml",
        "system": false
    });
    let bin = env!("CARGO_BIN_EXE_archkeel-core");
    let mut child = Command::new(bin)
        .args(["scan", "--store", inside.to_str().ok_or("utf8")?])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(serde_json::to_string(&req)?.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("outside the project root"));
    Ok(())
}
