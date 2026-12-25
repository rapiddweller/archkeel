// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Unit tests for `SourceInventory`, `compiler_evidence_key`, and `definition_body_digests`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_facts::identity::sha256_hex;

use crate::{definition_body_digests, DefinitionBodySpan, Identity, Refusal, SourceInventory};

/// The inventory of one run: the run's `ContractDirectories` lists the work tree once.
fn snapshot_digests(identity: &Identity<'_>, extra: &[String]) -> Result<SourceInventory, Refusal> {
    let directories = crate::ContractFiles::directory(identity, 1 << 26, None)?;
    crate::snapshot_digests(identity, directories.listing()?, extra)
}

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempGitRepo(PathBuf);

impl TempGitRepo {
    fn new(label: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-runner-inv-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempGitRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) {
    let bin = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    let status = Command::new(bin)
        .args(args)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

fn commit_all(root: &Path, msg: &str) {
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            msg,
        ],
    );
}

#[test]
fn snapshot_digests_excludes_contract_nodes_and_story_sidecars_and_hashes_cargo_locks() {
    let repo = TempGitRepo::new("basic");
    let r = repo.path();
    git(r, &["init", "-q"]);
    fs::create_dir_all(r.join("src")).unwrap();
    fs::create_dir_all(r.join(".archkeel/stories")).unwrap();
    fs::write(
        r.join("archkeel.toml"),
        "[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    fs::write(
        r.join(".archkeel.json"),
        "{\"schema\":\"archkeel-contract-6\",\"id\":\"app\"}\n",
    )
    .unwrap();
    fs::write(r.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    fs::write(
        r.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(r.join("Cargo.lock"), "version = 4\n").unwrap();
    fs::write(r.join(".archkeel/stories/s1.story.json"), "{}\n").unwrap();
    fs::write(r.join(".archkeel.draft.json"), "{}\n").unwrap();
    commit_all(r, "init");

    let root_str = r.to_str().unwrap();
    let ident = Identity {
        root: root_str,
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let inv1 = snapshot_digests(&ident, &[]).unwrap();
    assert!(!inv1.dirty);
    assert!(!inv1.entries.contains_key(".archkeel.json"));
    assert!(!inv1.entries.contains_key(".archkeel/stories/s1.story.json"));
    assert!(!inv1.entries.contains_key(".archkeel.draft.json"));
    assert_eq!(
        inv1.entries.get("src/lib.rs"),
        Some(&sha256_hex(b"pub fn a() {}\n"))
    );
    assert_eq!(
        inv1.entries.get("Cargo.lock"),
        Some(&sha256_hex(b"version = 4\n"))
    );

    // Editing `.archkeel.json` must keep `SourceInventory.digest` unchanged.
    fs::write(
        r.join(".archkeel.json"),
        "{\"schema\":\"archkeel-contract-6\",\"id\":\"app\",\"rules\":[]}\n",
    )
    .unwrap();
    let inv2 = snapshot_digests(&ident, &[]).unwrap();
    assert_eq!(inv1.digest, inv2.digest);
    assert!(inv2.dirty);

    // Deleting a tracked file records "missing" without error.
    fs::remove_file(r.join("src/lib.rs")).unwrap();
    let inv3 = snapshot_digests(&ident, &[]).unwrap();
    assert_eq!(
        inv3.entries.get("src/lib.rs").map(String::as_str),
        Some("missing")
    );
    assert_ne!(inv2.digest, inv3.digest);
}

#[test]
fn definition_body_digests_matches_exact_line_slices_and_rejects_out_of_range() {
    let repo = TempGitRepo::new("body");
    let r = repo.path();
    fs::create_dir_all(r.join("src")).unwrap();
    fs::write(
        r.join("src/mod.py"),
        "def f1():\n    return 1\n\ndef f2():\n    return 2\n",
    )
    .unwrap();
    let root_str = r.to_str().unwrap();
    // `def-2` separates the two spans of lines 1 to 2.
    let spans = vec![
        DefinitionBodySpan {
            id: "def-1".to_owned(),
            path: "src/mod.py".to_owned(),
            start_line: 1,
            end_line: 2,
        },
        DefinitionBodySpan {
            id: "def-2".to_owned(),
            path: "src/mod.py".to_owned(),
            start_line: 4,
            end_line: 5,
        },
        DefinitionBodySpan {
            id: "same-lines".to_owned(),
            path: "src/mod.py".to_owned(),
            start_line: 1,
            end_line: 2,
        },
    ];
    let got = definition_body_digests(root_str, false, &spans, 1 << 20).unwrap();
    assert_eq!(
        got.get("def-1"),
        Some(&sha256_hex(b"def f1():\n    return 1"))
    );
    assert_eq!(got.get("same-lines"), got.get("def-1"));
    assert_eq!(
        got.get("def-2"),
        Some(&sha256_hex(b"def f2():\n    return 2"))
    );

    fs::write(r.join("src/mod.py"), b"one\r\ntwo\r\n\nlast\n").unwrap();
    let got = definition_body_digests(root_str, false, &spans, 1 << 20).unwrap();
    assert_eq!(got.get("def-1"), Some(&sha256_hex(b"one\r\ntwo\r")));
    assert_eq!(got.get("same-lines"), Some(&sha256_hex(b"one\r\ntwo\r")));
    assert_eq!(got.get("def-2"), Some(&sha256_hex(b"last\n")));

    let bad = vec![DefinitionBodySpan {
        id: "bad".to_owned(),
        path: "src/mod.py".to_owned(),
        start_line: 4,
        end_line: 99,
    }];
    assert!(definition_body_digests(root_str, false, &bad, 1 << 20).is_err());

    let missing = vec![DefinitionBodySpan {
        id: "missing".to_owned(),
        path: "src/missing.py".to_owned(),
        start_line: 1,
        end_line: 1,
    }];
    assert!(definition_body_digests(root_str, false, &missing, 1 << 20).is_err());
}

#[cfg(unix)]
#[test]
fn snapshot_digests_hashes_symlink_leaf_and_refuses_symlinked_parent_directory() {
    use std::os::unix::fs::symlink;

    let repo = TempGitRepo::new("symlinks");
    let r = repo.path();
    git(r, &["init", "-q"]);
    fs::create_dir_all(r.join("src")).unwrap();
    fs::write(
        r.join("archkeel.toml"),
        "[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    fs::write(r.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    symlink("src/lib.rs", r.join("leaf_link")).unwrap();
    commit_all(r, "init");

    let root_str = r.to_str().unwrap();
    let ident = Identity {
        root: root_str,
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let inv = snapshot_digests(&ident, &[]).unwrap();
    assert_eq!(
        inv.entries.get("leaf_link").map(String::as_str),
        Some("link:src/lib.rs")
    );

    let outside = TempGitRepo::new("outside");
    fs::write(outside.path().join("f.py"), "x = 1\n").unwrap();
    fs::create_dir_all(r.join("pkg/sub")).unwrap();
    fs::write(r.join("pkg/sub/f.py"), "x = 1\n").unwrap();
    commit_all(r, "add pkg/sub/f.py");
    fs::remove_dir_all(r.join("pkg/sub")).unwrap();
    symlink(outside.path(), r.join("pkg/sub")).unwrap();

    let err = snapshot_digests(&ident, &[]).unwrap_err();
    assert!(
        err.reason.contains("snapshot path has a linked parent"),
        "unexpected refusal: {err:?}"
    );
}

#[cfg(unix)]
#[test]
fn snapshot_digests_distinguishes_symlinks_with_invalid_utf8_targets() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;

    let repo = TempGitRepo::new("nonutf8-links");
    let r = repo.path();
    git(r, &["init", "-q"]);
    fs::create_dir_all(r.join("src")).unwrap();
    fs::write(
        r.join("archkeel.toml"),
        "[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    fs::write(r.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    symlink(OsStr::from_bytes(b"\xff\x01"), r.join("lnk_a")).unwrap();
    symlink(OsStr::from_bytes(b"\xfe\x01"), r.join("lnk_b")).unwrap();
    commit_all(r, "init");

    let ident = Identity {
        root: r.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let inv = snapshot_digests(&ident, &[]).unwrap();
    assert_eq!(
        inv.entries.get("lnk_a").map(String::as_str),
        Some("link-hex:ff01")
    );
    assert_eq!(
        inv.entries.get("lnk_b").map(String::as_str),
        Some("link-hex:fe01")
    );
    assert_ne!(inv.entries.get("lnk_a"), inv.entries.get("lnk_b"));
}

#[test]
fn rust_identity_tracks_ignored_sibling_locks_without_changing_base_entries() {
    use crate::{scope_toolchain_identity, CodeIndex, PartPolicy};
    let repo = TempGitRepo::new("lock-scope");
    let r = repo.path();
    git(r, &["init", "-q"]);
    fs::create_dir(r.join("nested")).unwrap();
    fs::write(r.join(".gitignore"), "Cargo.lock\n").unwrap();
    for manifest in ["Cargo.toml", "nested/Cargo.toml"] {
        fs::write(r.join(manifest), "[workspace]\n").unwrap();
    }
    commit_all(r, "init");
    let ident = crate::tests::identity(r.to_str().unwrap());
    let policy = |language| {
        let config =
            format!("[scan]\nlanguage = '{language}'\nroots = ['src']\nnamespace = 'app'\n");
        PartPolicy::from_config(
            &crate::producers::settings::parse(config.as_bytes(), "archkeel.toml", true).unwrap(),
        )
    };
    let rust = policy("rust");
    let python = policy("python");
    let keys = || {
        let inventory = snapshot_digests(&ident, &[]).unwrap();
        let scoped = |parts: &[&PartPolicy]| {
            let mut inv = inventory.clone();
            let tools = scope_toolchain_identity(
                parts.iter().copied(),
                &mut inv,
                CodeIndex {
                    navigation: Some(false),
                },
            )
            .unwrap();
            (inv.digest, tools.base)
        };
        let (base, code) = scoped(&[&rust]);
        assert_eq!(scoped(&[&python, &rust]), (base.clone(), code.clone()));
        assert_eq!(
            scoped(&[&rust, &python, &rust]),
            (base.clone(), code.clone())
        );
        assert_eq!(scoped(&[&python]), (inventory.digest, None));
        (base, code.unwrap())
    };
    let (base, mut last) = keys();
    for (name, bytes) in [
        ("Cargo.lock", "version = 3\n"),
        ("nested/Cargo.lock", "version = 3\n"),
        ("nested/Cargo.lock", "version = 4\n"),
    ] {
        fs::write(r.join(name), bytes).unwrap();
        let (next_base, next) = keys();
        assert_eq!(base, next_base);
        assert_ne!(last, next);
        last = next;
    }
    git(r, &["add", "-f", "Cargo.lock"]);
    let (tracked, same) = keys();
    assert_ne!(base, tracked);
    assert_eq!(last, same);
}

fn scope_policy(language: &str) -> crate::PartPolicy {
    let config = format!("[scan]\nlanguage = '{language}'\nroots = ['src']\nnamespace = 'app'\n");
    crate::PartPolicy::from_config(
        &crate::producers::settings::parse(config.as_bytes(), "archkeel.toml", true).unwrap(),
    )
}

/// The Base part of the toolchain identity of `parts` for the live tree.
fn base_inputs(ident: &Identity<'_>, parts: &[&crate::PartPolicy]) -> Option<String> {
    let mut inventory = snapshot_digests(ident, &[]).unwrap();
    let index = crate::CodeIndex {
        navigation: Some(false),
    };
    crate::scope_toolchain_identity(parts.iter().copied(), &mut inventory, index)
        .unwrap()
        .base
}

/// Change each Git-ignored extra input in turn and check the Base part of the selected scope.
fn assert_extra_inputs_bind_base(language: &str, ignored: &str, listed: &[&str], extras: &[&str]) {
    let repo = TempGitRepo::new(language);
    let r = repo.path();
    git(r, &["init", "-q"]);
    fs::write(r.join(".gitignore"), format!("{ignored}\nscratch/\n")).unwrap();
    for path in listed {
        fs::create_dir_all(r.join(path).parent().unwrap()).unwrap();
        fs::write(r.join(path), "[workspace]\n").unwrap();
    }
    commit_all(r, "init");
    let ident = crate::tests::identity(r.to_str().unwrap());
    let (scope, python) = (scope_policy(language), scope_policy("python"));
    assert_eq!(base_inputs(&ident, &[&python]), None);
    let mut last = base_inputs(&ident, &[&scope]).unwrap();
    for (path, bytes) in extras
        .iter()
        .flat_map(|path| [(path, "1\n"), (path, "2\n")])
    {
        fs::create_dir_all(r.join(path).parent().unwrap()).unwrap();
        fs::write(r.join(path), bytes).unwrap();
        let next = base_inputs(&ident, &[&scope, &python, &scope]).unwrap();
        assert_ne!(last, next, "{path} {bytes}");
        assert_eq!(base_inputs(&ident, &[&python]), None);
        last = next;
    }
    // #3013 keeps this part open: an ignored file that no producer names stays outside the keys.
    fs::create_dir(r.join("scratch")).unwrap();
    fs::write(r.join("scratch/gen.txt"), "x\n").unwrap();
    assert_eq!(base_inputs(&ident, &[&scope]).unwrap(), last);
}

#[test]
fn ignored_package_configs_bind_the_base_part_of_a_dart_scope() {
    let listed = ["pubspec.yaml", "pkg/pubspec.yaml"];
    let extras = [
        ".dart_tool/package_config.json",
        "pkg/.dart_tool/package_config.json",
        "pubspec_overrides.yaml",
        "pubspec.lock",
        "package_config.json",
        ".packages",
        "pkg/pubspec_overrides.yaml",
    ];
    assert_extra_inputs_bind_base(
        "dart",
        ".dart_tool/\npubspec_overrides.yaml\npubspec.lock\npackage_config.json\n.packages",
        &listed,
        &extras,
    );
}

#[cfg(unix)]
#[test]
fn extra_input_below_a_linked_directory_is_a_state_and_no_refusal() {
    let repo = TempGitRepo::new("dart-link");
    let target = TempGitRepo::new("dart-link-target");
    let r = repo.path();
    git(r, &["init", "-q"]);
    fs::write(r.join(".gitignore"), ".dart_tool\n").unwrap();
    fs::write(r.join("pubspec.yaml"), "name: app\n").unwrap();
    commit_all(r, "init");
    fs::write(target.path().join("package_config.json"), "{}\n").unwrap();
    std::os::unix::fs::symlink(target.path(), r.join(".dart_tool")).unwrap();
    let ident = crate::tests::identity(r.to_str().unwrap());
    let inventory = snapshot_digests(&ident, &[]).unwrap();
    assert_eq!(
        inventory
            .state_of(".dart_tool/package_config.json")
            .map(String::as_str),
        Some("linked-parent:.dart_tool")
    );
}
