// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Integration tests for `archkeel-core scan --store` Code-layer projection, eval isolation,
//! build isolation, and rule-only contract edit reuse.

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
            "archkeel-core-code-pub-{label}-{}-{id}",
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
    let status = Command::new("git").current_dir(root).args(args).status()?;
    if !status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(())
}

fn write_python_repo_with_tests(root: &Path) -> Result<(), Box<dyn Error>> {
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"src\"]\nnamespace = \"app\"\npython = \"3.11\"\n",
    )?;
    fs::create_dir_all(root.join("src/app"))?;
    fs::write(root.join("src/app/__init__.py"), "")?;
    fs::write(
        root.join("src/app/helper.py"),
        "def compute() -> int:\n    return 42\n",
    )?;
    fs::write(
        root.join("src/app/core.py"),
        "from app import helper\n\ndef ok() -> int:\n    return helper.compute()\n",
    )?;
    fs::create_dir_all(root.join("tests"))?;
    fs::write(root.join("tests/__init__.py"), "")?;
    fs::write(
        root.join("tests/test_core.py"),
        "from app.core import ok\n\ndef test_ok() -> None:\n    assert ok() == 42\n",
    )?;
    fs::write(
        root.join(".archkeel.json"),
        serde_json::to_string_pretty(&json!({
            "schema": "archkeel-contract-6",
            "id": "demo",
            "decided_by": "architect",
            "responsibilities": ["Own core app"],
            "forbidden_responsibilities": [],
            "modules": ["app", "app.core", "app.helper"],
            "rules": [{
                "kind": "limit",
                "id": "FILE-LIMIT",
                "rationale": "Limit the size of each source file.",
                "provenance": ["archkeel.toml"],
                "decided_by": "architect",
                "metric": "physical_lines",
                "unit": "file",
                "max": 500,
                "source": { "include": ["src/app/*.py"] }
            }]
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
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    )?;
    Ok(())
}

fn write_rust_repo_with_tests(root: &Path) -> Result<(), Box<dyn Error>> {
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"mini\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"rust\"\nroots = [\".\"]\nnamespace = \"mini\"\n",
    )?;
    fs::create_dir_all(root.join("src"))?;
    fs::write(root.join("src/lib.rs"), "pub fn ping() -> i32 { 1 }\n")?;
    fs::create_dir_all(root.join("tests"))?;
    fs::write(
        root.join("tests/smoke.rs"),
        "#[test]\nfn smoke_ping() { assert_eq!(mini::ping(), 1); }\n",
    )?;
    fs::write(
        root.join(".archkeel.json"),
        serde_json::to_string_pretty(&json!({
            "schema": "archkeel-contract-6",
            "id": "mini",
            "decided_by": "architect",
            "responsibilities": ["Own mini"],
            "forbidden_responsibilities": [],
            "modules": ["mini"],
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
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    )?;
    Ok(())
}

fn run_scan_store_with_env(
    cache_root: &Path,
    req: &Value,
    envs: &[(&str, &str)],
) -> Result<Value, Box<dyn Error>> {
    let bin = env!("CARGO_BIN_EXE_archkeel-core");
    let mut cmd = Command::new(bin);
    cmd.args(["scan", "--store", cache_root.to_str().ok_or("utf8 cache")?])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(serde_json::to_string(req)?.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(format!(
            "scan --store failed ({:?}): {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn run_python_sqlite_json(script: &str, args: &[&str]) -> Result<Value, Box<dyn Error>> {
    let out = Command::new("python3")
        .arg("-c")
        .arg(script)
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "python sqlite check failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn assert_base_isolation_and_code_union(
    base_only: &Value,
    built: &Value,
    code_path: &str,
    expected_findings: usize,
) -> Result<(), Box<dyn Error>> {
    // Counter-example: Base tables (element, relation) must be identical whether code_index was false or true,
    // and attached Code layer must pass PRAGMA foreign_key_check and isolate test entities/bodies/navigation.
    let inspect = run_python_sqlite_json(
        r#"
import json, sqlite3, sys
base_a, base_b, code_db = sys.argv[1], sys.argv[2], sys.argv[3]
ca = sqlite3.connect(base_a)
cb = sqlite3.connect(base_b)
elems_a = ca.execute("SELECT id, name, kind, part, is_test FROM element ORDER BY id").fetchall()
elems_b = cb.execute("SELECT id, name, kind, part, is_test FROM element ORDER BY id").fetchall()
rels_a = ca.execute("SELECT id, source, target, kind, resolution FROM relation ORDER BY id").fetchall()
rels_b = cb.execute("SELECT id, source, target, kind, resolution FROM relation ORDER BY id").fetchall()
assert elems_a == elems_b, (elems_a, elems_b)
assert rels_a == rels_b, (rels_a, rels_b)
cb.execute("ATTACH DATABASE ? AS code", (code_db,))
fk = cb.execute("PRAGMA code.foreign_key_check").fetchall()
assert not fk, f"code FK violations: {fk}"
code_elems = [r[0] for r in cb.execute("SELECT name FROM code.code_element ORDER BY id").fetchall()]
bodies = cb.execute("SELECT COUNT(*) FROM code.code_body").fetchone()[0]
files = cb.execute("SELECT COUNT(*) FROM code.code_file").fetchone()[0]
gaps = cb.execute("SELECT path, kind, reason FROM code.code_file_gap").fetchall()
cov = cb.execute("SELECT test_definitions FROM code.code_coverage").fetchone()[0]
# File and location numbers only have meaning within their own store.
definition = cb.execute("""
    SELECT f.path, l.line FROM code.code_element e
    JOIN code.location l ON l.loc_id=e.source_loc_id
    JOIN code.source_file f ON f.file_id=l.file_id
    WHERE e.name='tests.test_core.test_ok'
""").fetchall()
calls = cb.execute("""
    SELECT f.path, l.line FROM code.code_relation r
    JOIN code.code_element e ON e.id=r.source
    JOIN code.code_relation_evidence ev ON ev.relation_id=r.id
    JOIN code.location l ON l.loc_id=ev.loc_id
    JOIN code.source_file f ON f.file_id=l.file_id
    WHERE e.name='tests.test_core.test_ok' AND r.kind='call'
""").fetchall()
assert definition == [('tests/test_core.py', 3)], definition
assert ('tests/test_core.py', 4) in calls, calls
print(json.dumps({
    "code_elems": code_elems,
    "findings": cb.execute("SELECT COUNT(*) FROM violation WHERE rule='FILE-LIMIT'").fetchone()[0],
    "bodies": bodies,
    "files": files,
    "gaps": gaps,
    "cov_tests": cov,
}))
"#,
        &[
            base_only["store_path"].as_str().ok_or("a")?,
            built["store_path"].as_str().ok_or("b")?,
            code_path,
        ],
    )?;
    assert!(inspect["bodies"].as_i64().unwrap_or(0) >= 3);
    assert!(inspect["files"].as_i64().unwrap_or(0) >= 4);
    assert_eq!(inspect["cov_tests"], 1);
    assert_eq!(inspect["findings"], expected_findings);
    let code_elems = inspect["code_elems"].as_array().ok_or("code_elems")?;
    assert!(code_elems.iter().any(|v| v == "tests.test_core.test_ok"));
    Ok(())
}

fn assert_rule_only_edit_reuses_code(
    repo: &Path,
    cache_dir: &Path,
    with_code_req: &Value,
    built: &Value,
    code_key: &Value,
) -> Result<(), Box<dyn Error>> {
    let path = repo.join(".archkeel.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path)?)?;
    contract["rules"][0]["max"] = json!(3);
    fs::write(path, serde_json::to_string_pretty(&contract)?)?;
    let after_edit = run_scan_store_with_env(cache_dir, with_code_req, &[])?;
    assert_eq!(after_edit["status"], "built");
    assert_ne!(after_edit["decision_key"], built["decision_key"]);
    assert_eq!(after_edit["evidence_key"], built["evidence_key"]);
    assert_eq!(after_edit["code_store"]["status"], "hit");
    assert_eq!(&after_edit["code_store"]["code_key"], code_key);
    let reused_path = after_edit["code_store"]["store_path"]
        .as_str()
        .ok_or("reused Code path")?;
    assert_base_isolation_and_code_union(built, &after_edit, reused_path, 1)?;

    fs::write(
        repo.join("src/app/helper.py"),
        "def compute() -> int:\n    return 43\n",
    )?;
    let changed = run_scan_store_with_env(cache_dir, with_code_req, &[])?;
    assert_eq!(changed["status"], "built");
    assert_ne!(changed["evidence_key"], built["evidence_key"]);
    assert_eq!(changed["code_store"]["status"], "built");
    assert_ne!(&changed["code_store"]["code_key"], code_key);
    Ok(())
}

#[test]
fn code_store_verification_hit_miss_rule_edit_and_eval_isolation() -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("py-iso")?;
    let cache_base_only = TempDir::new("cache-base")?;
    let cache_with_code = TempDir::new("cache-code")?;
    write_python_repo_with_tests(repo.path())?;

    let root_str = repo.path().to_str().ok_or("utf8")?;
    let base_only_req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root_str,
        "config": "archkeel.toml",
        "system": false,
        "code_index": false
    });
    let with_code_req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root_str,
        "config": "archkeel.toml",
        "system": false,
        "code_index": true
    });

    let base_only = run_scan_store_with_env(cache_base_only.path(), &base_only_req, &[])?;
    assert_eq!(base_only["status"], "built");
    assert!(base_only.get("code_store").is_none());

    let built = run_scan_store_with_env(cache_with_code.path(), &with_code_req, &[])?;
    assert_eq!(built["status"], "built");
    assert_eq!(built["decision_key"], base_only["decision_key"]);
    assert_eq!(built["evidence_key"], base_only["evidence_key"]);
    let code_receipt = built.get("code_store").ok_or("missing code_store")?;
    assert_eq!(code_receipt["status"], "built");
    let code_path = code_receipt["store_path"].as_str().ok_or("code path")?;
    assert!(code_path.contains("--code-"));
    assert!(Path::new(code_path).is_file());

    assert_base_isolation_and_code_union(&base_only, &built, code_path, 0)?;

    // Second run: both Base and Code hit.
    let hit = run_scan_store_with_env(cache_with_code.path(), &with_code_req, &[])?;
    assert_eq!(hit["status"], "hit");
    assert_eq!(hit["code_store"]["status"], "hit");

    assert_rule_only_edit_reuses_code(
        repo.path(),
        cache_with_code.path(),
        &with_code_req,
        &built,
        &code_receipt["code_key"],
    )
}

#[test]
fn code_store_discovery_never_builds_rustc_facts_even_with_allow_build(
) -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("rs-no-build")?;
    let cache = TempDir::new("rs-cache")?;
    write_rust_repo_with_tests(repo.path())?;

    let req = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "discovery",
        "root": repo.path().to_str().ok_or("utf8")?,
        "config": "archkeel.toml",
        "code_index": true,
        "rust_navigation": true
    });
    // Without the Code collection policy, ARCHKEEL_ALLOW_BUILD=1 + broken ARCHKEEL_FACTS_CACHE/RUSTUP_HOME
    // would fail attempting to build/run rustc_facts during Discovery code indexing.
    let res = run_scan_store_with_env(
        cache.path(),
        &req,
        &[
            ("ARCHKEEL_ALLOW_BUILD", "1"),
            ("ARCHKEEL_FACTS_CACHE", "/nonexistent/archkeel-facts-cache"),
            ("RUSTUP_HOME", "/nonexistent/rustup"),
        ],
    )?;
    assert_eq!(res["status"], "built");
    assert_eq!(res["artifact_kind"], "discovery");
    assert_eq!(res["code_store"]["status"], "built");
    assert!(!repo.path().join("target/archkeel-rustc-facts").exists());

    let hit = run_scan_store_with_env(
        cache.path(),
        &req,
        &[
            ("ARCHKEEL_ALLOW_BUILD", "1"),
            ("ARCHKEEL_FACTS_CACHE", "/nonexistent/archkeel-facts-cache"),
            ("RUSTUP_HOME", "/nonexistent/rustup"),
        ],
    )?;
    assert_eq!(hit["status"], "hit");
    assert_eq!(hit["code_store"]["status"], "hit");
    Ok(())
}

#[test]
fn adding_code_to_a_warm_base_never_opens_the_compiler_cache() -> Result<(), Box<dyn Error>> {
    let repo = TempDir::new("rs-warm")?;
    write_rust_repo_with_tests(repo.path())?;
    for (mode, system) in [
        ("discovery", false),
        ("verification", false),
        ("verification", true),
    ] {
        let cache = TempDir::new("warm-base")?;
        let scratch = TempDir::new("compiler")?;
        let facts = scratch.path().join("facts");
        let env = [
            ("ARCHKEEL_ALLOW_BUILD", "1"),
            ("ARCHKEEL_FACTS_CACHE", facts.to_str().ok_or("utf8")?),
            ("RUSTUP_HOME", scratch.path().to_str().ok_or("utf8")?),
        ];
        let mut req = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": mode,
            "root": repo.path(),
            "config": "archkeel.toml",
            "system": system,
            "code_index": false
        });
        let base = run_scan_store_with_env(cache.path(), &req, &env)?;
        assert_eq!(base["status"], "built");
        // Base may request compiler receipts. Only observe the subsequent Code build.
        if facts.exists() {
            fs::remove_dir_all(&facts)?;
        }
        req["code_index"] = json!(true);
        let code = run_scan_store_with_env(cache.path(), &req, &env)?;
        assert_eq!(code["status"], "hit");
        assert_eq!(code["code_store"]["status"], "built");
        assert_eq!(code["decision_key"], base["decision_key"]);
        assert!(
            !facts.exists(),
            "compiler cache opened for {mode}, system={system}"
        );
    }
    Ok(())
}
