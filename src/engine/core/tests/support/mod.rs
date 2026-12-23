// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared fixtures of the `check-identity` tests: a temporary Git repository, one core run and a
//! seeded Base store.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_store::{
    write_base_store, ArtifactKind, BaseStoreInput, BaseTables, SnapshotMeta, StorePlan,
};
use serde_json::{json, Value};

static SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-core-bin-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(fs::canonicalize(&dir)?))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn git_cmd(root: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
    let bin = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    let status = Command::new(bin).args(args).current_dir(root).status()?;
    assert!(status.success(), "git {args:?} failed");
    Ok(())
}

pub(crate) fn seed_rust_repo(r: &Path) -> Result<(), Box<dyn Error>> {
    git_cmd(r, &["init", "-q"])?;
    fs::create_dir_all(r.join("src"))?;
    fs::write(
        r.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    fs::write(r.join("Cargo.lock"), "version = 4\n")?;
    fs::write(
        r.join("archkeel.toml"),
        "[scan]\nlanguage = \"rust\"\nroots = [\"src\"]\nnamespace = \"app\"\n",
    )?;
    fs::write(r.join("src/lib.rs"), "pub fn f() -> u32 { 1 }\n")?;
    fs::write(
        r.join(".archkeel.json"),
        serde_json::to_string_pretty(&json!({
            "schema": "archkeel-contract-6",
            "id": "app",
            "responsibilities": ["Own app."],
            "rules": []
        }))?,
    )?;
    commit(r, "init")
}

/// Stage all files of `r` and commit them with the message `msg`.
pub(crate) fn commit(r: &Path, msg: &str) -> Result<(), Box<dyn Error>> {
    git_cmd(r, &["add", "-A"])?;
    git_cmd(
        r,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            msg,
        ],
    )
}

pub(crate) fn run_check_identity(
    payload: &Value,
    allow_build: bool,
) -> Result<Value, Box<dyn Error>> {
    run_check_identity_with_path(payload, allow_build, None)
}

pub(crate) fn run_check_identity_with_path(
    payload: &Value,
    allow_build: bool,
    path_override: Option<&str>,
) -> Result<Value, Box<dyn Error>> {
    let bin = env!("CARGO_BIN_EXE_archkeel-core");
    let mut cmd = Command::new(bin);
    cmd.arg("check-identity")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if allow_build {
        cmd.env("ARCHKEEL_ALLOW_BUILD", "1");
    } else {
        cmd.env_remove("ARCHKEEL_ALLOW_BUILD");
    }
    if let Some(path) = path_override {
        cmd.env("PATH", path);
    }
    let mut child = cmd.spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(&serde_json::to_vec(payload)?)?;
    }
    let out = child.wait_with_output()?;
    assert!(
        out.status.success(),
        "check-identity failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

pub(crate) fn text<'a>(val: &'a Value, key: &str) -> Result<&'a str, Box<dyn Error>> {
    val[key]
        .as_str()
        .ok_or_else(|| format!("missing string field {key}").into())
}

pub(crate) fn seed_base_store(
    cache_root: &Path,
    identity: &Value,
    compiler_evidence_key: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    let repo_hash = text(identity, "repo_hash")?;
    let ev_key = text(identity, "evidence_key")?;
    let dec_key = text(identity, "decision_key")?;
    let eval_build = text(identity, "eval_build")?;
    let canonical_root = text(identity, "canonical_root")?;
    let git_head = text(identity, "git_head")?;
    let seeded_path = cache_root
        .join(repo_hash)
        .join(format!("{dec_key}.sqlite3"));
    write_base_store(
        &StorePlan {
            cache_root: cache_root.to_path_buf(),
            repo_hash: repo_hash.to_owned(),
            final_path: seeded_path.clone(),
            max_cache_bytes: 64 << 20,
            max_generation_bytes: 32 << 20,
        },
        BaseStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: ev_key,
                decision_key: Some(dec_key),
                code_key: None,
                compiler_evidence_key: Some(compiler_evidence_key),
                eval_build: Some(eval_build),
                root: canonical_root,
                contract_revision: identity["contract_revision"].as_str(),
                contract_digest: None,
                built_at_head: Some(git_head),
                built_dirty: Some(false),
                system_id: None,
                system_name: None,
                limitations_recorded: true,
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &BaseTables::default(),
        },
    )?;
    Ok(seeded_path)
}
