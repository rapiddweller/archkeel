// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Integration tests for `archkeel-core check-identity`, including Condition 1 (`allow_build` toggle).

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_store::{
    probe_store, write_base_store, ArtifactKind, BaseStoreInput, BaseTables, LayerKind,
    ProbeOutcome, SnapshotMeta, StoreIdentityCheck, StorePlan,
};
use serde_json::{json, Value};

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-core-bin-{label}-{}-{id}",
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
        "/usr/bin/git"
    };
    let status = Command::new(bin).args(args).current_dir(root).status()?;
    assert!(status.success(), "git {args:?} failed");
    Ok(())
}

fn seed_rust_repo(r: &Path) -> Result<(), Box<dyn Error>> {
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
            "init",
        ],
    )
}

fn run_check_identity(payload: &Value, allow_build: bool) -> Result<Value, Box<dyn Error>> {
    run_check_identity_with_path(payload, allow_build, None)
}

fn run_check_identity_with_path(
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

fn text<'a>(val: &'a Value, key: &str) -> Result<&'a str, Box<dyn Error>> {
    val[key]
        .as_str()
        .ok_or_else(|| format!("missing string field {key}").into())
}

fn seed_base_store(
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

fn assert_probe_incompatible(
    cache_root: &Path,
    seeded_path: PathBuf,
    probed: &Value,
) -> Result<(), Box<dyn Error>> {
    let probe = probe_store(
        &StorePlan {
            cache_root: cache_root.to_path_buf(),
            repo_hash: text(probed, "repo_hash")?.to_owned(),
            final_path: seeded_path,
            max_cache_bytes: 64 << 20,
            max_generation_bytes: 32 << 20,
        },
        &StoreIdentityCheck {
            canonical_root: text(probed, "canonical_root")?,
            layer: LayerKind::Base,
            evidence_key: text(probed, "evidence_key")?,
            secondary_key: text(probed, "decision_key")?,
            eval_build: Some(text(probed, "eval_build")?),
        },
    )?;
    assert!(
        matches!(probe, ProbeOutcome::Incompatible { .. }),
        "{probe:?}"
    );
    Ok(())
}

#[test]
fn condition_1_allow_build_false_store_misses_when_probed_with_allow_build_true(
) -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("cond1")?;
    let cache = TempDir::new("cond1-cache")?;
    seed_rust_repo(repo.path())?;

    let req = json!({
        "root": repo.path().to_str().ok_or("non-utf8 repo")?,
        "config": "archkeel.toml",
        "cache_root": cache.path().to_str().ok_or("non-utf8 cache")?,
    });
    let no_build = run_check_identity(&req, false)?;
    assert_eq!(no_build["compiler_evidence_key"], "none");
    assert_eq!(no_build["base_store"]["status"], "missing");

    let seeded_path = seed_base_store(cache.path(), &no_build, "none")?;
    assert_eq!(
        run_check_identity(&req, false)?["base_store"]["status"],
        "hit"
    );

    let with_build = run_check_identity(&req, true)?;
    assert_ne!(with_build["compiler_evidence_key"], "none");
    assert_eq!(with_build["evidence_key"], no_build["evidence_key"]);
    assert_eq!(with_build["code_key"], no_build["code_key"]);
    assert_ne!(with_build["decision_key"], no_build["decision_key"]);
    assert_eq!(with_build["base_store"]["status"], "missing");

    assert_probe_incompatible(cache.path(), seeded_path, &with_build)
}

#[test]
fn condition_1_symmetric_allow_build_true_store_misses_when_probed_with_allow_build_false(
) -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("cond1-sym")?;
    let cache = TempDir::new("cond1-sym-cache")?;
    seed_rust_repo(repo.path())?;

    let req = json!({
        "root": repo.path().to_str().ok_or("non-utf8 repo")?,
        "config": "archkeel.toml",
        "cache_root": cache.path().to_str().ok_or("non-utf8 cache")?,
    });
    let with_build = run_check_identity(&req, true)?;
    let comp_key = text(&with_build, "compiler_evidence_key")?;
    assert_ne!(comp_key, "none");
    assert_eq!(with_build["base_store"]["status"], "missing");

    let seeded_path = seed_base_store(cache.path(), &with_build, comp_key)?;
    assert_eq!(
        run_check_identity(&req, true)?["base_store"]["status"],
        "hit"
    );

    let no_build = run_check_identity(&req, false)?;
    assert_eq!(no_build["compiler_evidence_key"], "none");
    assert_eq!(no_build["evidence_key"], with_build["evidence_key"]);
    assert_eq!(no_build["code_key"], with_build["code_key"]);
    assert_ne!(no_build["decision_key"], with_build["decision_key"]);
    assert_eq!(no_build["base_store"]["status"], "missing");

    assert_probe_incompatible(cache.path(), seeded_path, &no_build)
}

#[cfg(unix)]
#[test]
fn same_tree_with_two_cargo_versions_misses_the_store_probe() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;

    let repo = TempDir::new("cargo-ver")?;
    let cache = TempDir::new("cargo-ver-cache")?;
    let bin_a = TempDir::new("cargo-ver-a")?;
    let bin_b = TempDir::new("cargo-ver-b")?;
    seed_rust_repo(repo.path())?;

    for (dir, ver) in [
        (bin_a.path(), "cargo 1.88.0 (test-a)"),
        (bin_b.path(), "cargo 1.89.0 (test-b)"),
    ] {
        let stub = dir.join("cargo");
        fs::write(&stub, format!("#!/bin/sh\necho \"{ver}\"\n"))?;
        let mut perms = fs::metadata(&stub)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&stub, perms)?;
    }
    let sys_path = std::env::var("PATH").unwrap_or_default();
    let path_a = format!("{}:{sys_path}", bin_a.path().display());
    let path_b = format!("{}:{sys_path}", bin_b.path().display());

    let req = json!({
        "root": repo.path().to_str().ok_or("non-utf8 repo")?,
        "config": "archkeel.toml",
        "cache_root": cache.path().to_str().ok_or("non-utf8 cache")?,
    });
    let res_a = run_check_identity_with_path(&req, false, Some(&path_a))?;
    assert_eq!(res_a["base_store"]["status"], "missing");
    let seeded_path = seed_base_store(cache.path(), &res_a, "none")?;
    assert_eq!(
        run_check_identity_with_path(&req, false, Some(&path_a))?["base_store"]["status"],
        "hit"
    );

    let res_b = run_check_identity_with_path(&req, false, Some(&path_b))?;
    assert_ne!(res_b["evidence_key"], res_a["evidence_key"]);
    assert_ne!(res_b["code_key"], res_a["code_key"]);
    assert_ne!(res_b["decision_key"], res_a["decision_key"]);
    assert_eq!(res_b["base_store"]["status"], "missing");
    assert_probe_incompatible(cache.path(), seeded_path, &res_b)
}

#[cfg(unix)]
#[test]
fn sysroot_only_invalidates_code_for_scopes_with_rust() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;
    let repo = TempDir::new("tools")?;
    let a = TempDir::new("root-a")?;
    let b = TempDir::new("root-b")?;
    let root = repo.path();
    seed_rust_repo(root)?;
    for dir in [a.path(), b.path()] {
        let std = dir.join("lib/rustlib/src/rust/library/std/src");
        fs::create_dir_all(&std)?;
        fs::write(std.join("lib.rs"), "")?;
        let stub = dir.join("rustup");
        fs::write(
            &stub,
            "#!/bin/sh\nroot=$(dirname \"$0\")\necho \"$@\" >> \"$root/probes\"\necho \"$root\"\n",
        )?;
        fs::set_permissions(stub, fs::Permissions::from_mode(0o755))?;
    }
    let path = std::env::var("PATH")?;
    let check = |req: &Value, dir: &Path| {
        run_check_identity_with_path(req, false, Some(&format!("{}:{path}", dir.display())))
    };
    let rust = json!({"root":root,"config":"archkeel.toml"});
    let discovery =
        json!({"root":root,"config":"missing.toml","discovery":true,"config_optional":true});
    for request in [&rust, &discovery] {
        if request == &discovery {
            fs::create_dir_all(root.join("python"))?;
            fs::write(
                root.join("python/pyproject.toml"),
                "[project]\nname='app'\nversion='1'\n",
            )?;
            fs::write(root.join("python/app.py"), "x = 1\n")?;
            git_cmd(root, &["add", "python"])?;
        }
        let first = check(request, a.path())?;
        let second = check(request, b.path())?;
        assert_eq!(first["evidence_key"], second["evidence_key"]);
        assert_eq!(first["decision_key"], second["decision_key"]);
        assert_ne!(first["code_key"], second["code_key"]);
        assert_eq!(first["code_key"], check(request, a.path())?["code_key"]);
        let mut disabled = request.clone();
        disabled["rust_navigation"] = json!(false);
        assert_ne!(first["code_key"], check(&disabled, a.path())?["code_key"]);
    }
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage='python'\nroots=['python']\nnamespace='app'\n",
    )?;
    for dir in [a.path(), b.path()] {
        fs::remove_file(dir.join("probes"))?;
        let cargo = dir.join("cargo");
        fs::copy(dir.join("rustup"), cargo)?;
    }
    let python = check(&rust, a.path())?;
    let other = check(&rust, b.path())?;
    for key in ["evidence_key", "code_key", "decision_key"] {
        assert_eq!(python[key], other[key]);
    }
    assert!(!a.path().join("probes").exists());
    assert!(!b.path().join("probes").exists());
    Ok(())
}
