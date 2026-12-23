// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3013: a stored verdict must equal a fresh scan after a Git-ignored source changes.
//! The Git inventory is the only source: a collector reads no file outside it.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const RULE: &str = "DOMAIN-NO-HTTP";
const LIMIT: &str = "SMALL-FILES";
const CLEAN: &str = "VALUE = 1\n";
const BAD: &str = "from shop.http import send\nVALUE = send()\nA = 1\nB = 2\nC = 3\nD = 4\n";
static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self> {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-ignored-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(fs::canonicalize(&dir)?))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new("/usr/bin/git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .status()?;
    assert!(status.success(), "git {args:?} failed");
    Ok(())
}

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own this."]})
}

/// The Python fixture of the issue: the domain must not import HTTP, and files stay small.
fn seed(root: &Path, ignore: &str, files: &[(&str, &str)]) -> Result<()> {
    let rules = json!([
        {"id": RULE, "kind": "forbidden_dependency", "source": "shop.domain", "target": "shop.http",
         "include_type_checking": true, "rationale": "The domain must not depend on HTTP.",
         "provenance": ["README.md"], "decided_by": "architect"},
        {"id": LIMIT, "kind": "limit", "metric": "physical_lines", "unit": "file", "max": 4,
         "source": {"include": ["src/**/*.py"]}, "rationale": "Keep files small.",
         "provenance": ["README.md"], "decided_by": "architect"},
    ]);
    let base = [
        (
            "archkeel.toml",
            "[scan]\nlanguage=\"python\"\nroots=[\"src\"]\nnamespace=\"shop\"\n",
        ),
        (
            "pyproject.toml",
            "[project]\nname=\"shop\"\nversion=\"0\"\nrequires-python=\">=3.12\"\n",
        ),
        ("src/shop/__init__.py", ""),
        ("src/shop/domain/__init__.py", ""),
        ("src/shop/http/__init__.py", "def send():\n    return 1\n"),
        ("README.md", "fixture\n"),
    ];
    for (path, text) in base.iter().chain(files) {
        let file = root.join(path);
        fs::create_dir_all(file.parent().ok_or("no parent")?)?;
        fs::write(file, text)?;
    }
    let mut shop = node("shop");
    shop["rules"] = rules;
    fs::write(root.join(".archkeel.json"), shop.to_string())?;
    for (dir, id) in [("src/shop/domain", "domain"), ("src/shop/http", "http")] {
        fs::write(root.join(dir).join(".archkeel.json"), node(id).to_string())?;
    }
    fs::write(root.join(".gitignore"), format!("{ignore}\n"))?;
    git(root, &["init", "-q"])?;
    git(root, &["add", "."])?;
    git(root, &["commit", "-qm", "seed"])
}

struct Scan {
    receipt: Value,
    verdicts: Vec<(String, String)>,
    /// Imports of a module of the scanned namespace that the store resolves as external.
    external_local: i64,
}

fn scan(root: &Path, cache: &Path) -> Result<Scan> {
    let request = json!({
        "protocol": "archkeel-core-scan-2", "root": root, "config": "archkeel.toml",
        "mode": "verification", "explorer": true, "code_index": true, "topology": true,
    });
    let out = run(
        &["scan", "--store", cache.to_str().ok_or("utf8")?],
        &request,
    )?;
    let db = rusqlite::Connection::open(out["store_path"].as_str().ok_or("no store")?)?;
    let mut rows = db.prepare("select id, status from rule_verdict order by id")?;
    let verdicts = rows
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let external_local = db.query_row(
        "select count(*) from relation where kind = 'import_site' and resolution = 'external' \
         and source_name like 'shop%' and (target like '%shop.%' or target like '%:shop')",
        [],
        |row| row.get(0),
    )?;
    Ok(Scan {
        receipt: out,
        verdicts,
        external_local,
    })
}

fn run(args: &[&str], request: &Value) -> Result<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_archkeel-core"))
        .args(args)
        .env("ARCHKEEL_ALLOW_BUILD", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .as_mut()
        .ok_or("stdin")?
        .write_all(&serde_json::to_vec(request)?)?;
    let out = child.wait_with_output()?;
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn identity_matches(root: &Path, cache: &Path, receipt: &Value) -> Result<bool> {
    let request = json!({
        "root": root, "config": "archkeel.toml", "cache_root": cache,
        "expected_evidence_key": receipt["evidence_key"],
        "expected_decision_key": receipt["decision_key"],
        "expected_code_key": receipt["code_store"]["code_key"],
    });
    Ok(run(&["check-identity"], &request)?["matches_expected_decision"] == json!(true))
}

fn verdict<'a>(scan: &'a Scan, rule: &str) -> &'a str {
    scan.verdicts
        .iter()
        .find(|(id, _)| id == rule)
        .map_or("missing", |(_, status)| status.as_str())
}

/// Scan, write `after` to `path`, then scan the warm store and an empty store.
fn warm_and_cold(
    ignore: &str,
    files: &[(&str, &str)],
    path: &str,
    after: &str,
) -> Result<[Scan; 3]> {
    let (repo, warm, cold) = (
        TempDir::new("repo")?,
        TempDir::new("warm")?,
        TempDir::new("cold")?,
    );
    seed(&repo.0, ignore, files)?;
    let before = scan(&repo.0, &warm.0)?;
    fs::write(repo.0.join(path), after)?;
    Ok([before, scan(&repo.0, &warm.0)?, scan(&repo.0, &cold.0)?])
}

#[test]
fn a_change_of_an_ignored_python_source_keeps_the_stored_verdict_equal_to_a_fresh_scan(
) -> Result<()> {
    let gen = "src/shop/domain/gen.py";
    for files in [&[(gen, CLEAN)][..], &[][..]] {
        let [before, warm, cold] = warm_and_cold(gen, files, gen, BAD)?;
        assert_eq!(warm.verdicts, cold.verdicts);
        assert_eq!(verdict(&before, RULE), "PASS");
        assert_eq!(
            verdict(&cold, RULE),
            "PASS",
            "an ignored file is not scanned"
        );
        assert_eq!(
            verdict(&cold, LIMIT),
            "PASS",
            "limit and dependency rules agree"
        );
    }
    Ok(())
}

#[test]
fn a_tracked_file_in_an_ignored_directory_is_still_scanned() -> Result<()> {
    let (repo, cache) = (TempDir::new("repo")?, TempDir::new("cache")?);
    seed(&repo.0, "src/shop/domain/gen/", &[])?;
    let file = repo.0.join("src/shop/domain/gen/x.py");
    fs::create_dir_all(file.parent().ok_or("no parent")?)?;
    fs::write(&file, BAD)?;
    git(&repo.0, &["add", "-f", "src/shop/domain/gen/x.py"])?;
    git(&repo.0, &["commit", "-qm", "track"])?;
    let found = scan(&repo.0, &cache.0)?;
    assert_eq!(verdict(&found, RULE), "FAIL");
    assert_eq!(verdict(&found, LIMIT), "FAIL");
    Ok(())
}

#[test]
fn a_tracked_import_of_an_ignored_or_missing_module_is_unknown_and_never_external() -> Result<()> {
    let user = (
        "src/shop/domain/user.py",
        "from shop.http.gen import send\nV = send()\n",
    );
    for ignored in [Some("def send():\n    return 1\n"), None] {
        let (repo, cache) = (TempDir::new("repo")?, TempDir::new("cache")?);
        let mut files = vec![user];
        files.extend(ignored.map(|text| ("src/shop/http/gen.py", text)));
        seed(&repo.0, "src/shop/http/gen.py", &files)?;
        let found = scan(&repo.0, &cache.0)?;
        let present = ignored.is_some();
        assert_eq!(
            verdict(&found, RULE),
            "UNKNOWN",
            "ignored module present: {present}"
        );
        assert_eq!(found.external_local, 0, "ignored module present: {present}");
    }
    Ok(())
}

#[test]
fn a_new_ignored_file_next_to_an_import_probe_changes_neither_key_nor_result() -> Result<()> {
    let user = (
        "src/shop/domain/user.py",
        "from shop.http.gen import send\nV = send()\n",
    );
    let (repo, warm, cold) = (
        TempDir::new("repo")?,
        TempDir::new("warm")?,
        TempDir::new("cold")?,
    );
    seed(&repo.0, "src/shop/http/gen.py", &[user])?;
    let before = scan(&repo.0, &warm.0)?;
    fs::write(
        repo.0.join("src/shop/http/gen.py"),
        "def send():\n    return 1\n",
    )?;
    assert!(identity_matches(&repo.0, &warm.0, &before.receipt)?);
    let fresh = scan(&repo.0, &cold.0)?;
    assert_eq!(fresh.verdicts, before.verdicts);
    assert_eq!(
        fresh.receipt["evidence_key"],
        before.receipt["evidence_key"]
    );
    Ok(())
}
