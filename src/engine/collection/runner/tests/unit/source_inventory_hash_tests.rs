// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Unit tests for bounded directory FD traversal and exact read-byte budget enforcement.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_facts::identity::sha256_hex;

use super::{encode_link_target, hash_all_paths, hash_regular_file_within};
use crate::repository_root::Root;

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-runner-hash-{label}-{}-{id}",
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

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn hash_all_paths_handles_many_distinct_directories_with_bounded_fds() {
    let dir = TempDir::new("many-dirs");
    let root = Root::of(dir.path().to_str().unwrap()).unwrap();
    let mut paths = Vec::new();
    for idx in 0..320 {
        let sub = format!("tree/g{}/d{idx:03}", idx / 10);
        fs::create_dir_all(dir.path().join(&sub)).unwrap();
        let rel = format!("{sub}/f.txt");
        fs::write(dir.path().join(&rel), format!("payload-{idx}\n")).unwrap();
        paths.push(rel);
    }
    paths.push("tree/g0/d000/missing.txt".to_owned());

    let hashed = hash_all_paths(&root, &paths).unwrap();
    assert_eq!(hashed.len(), 321);
    assert_eq!(
        hashed.get("tree/g31/d319/f.txt"),
        Some(&sha256_hex(b"payload-319\n"))
    );
    assert_eq!(
        hashed.get("tree/g0/d000/missing.txt").map(String::as_str),
        Some("missing")
    );
}

#[cfg(unix)]
#[test]
fn dir_stack_bounds_open_fds_to_active_depth() {
    use rustix::fs::{openat, Mode, OFlags, CWD};

    let dir = TempDir::new("dirstack");
    fs::create_dir_all(dir.path().join("a/b/c")).unwrap();
    fs::create_dir_all(dir.path().join("x/y")).unwrap();
    let dir_flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let root_fd = openat(CWD, dir.path(), dir_flags, Mode::empty()).unwrap();
    let mut stack = super::DirStack::new(&root_fd, dir_flags);

    assert!(stack.resolve("a/b/c").unwrap().is_some());
    assert_eq!(stack.stack.len(), 3);

    assert!(stack.resolve("x/y").unwrap().is_some());
    assert_eq!(stack.stack.len(), 2);

    assert!(stack.resolve("").unwrap().is_some());
    assert_eq!(stack.stack.len(), 0);
}

#[test]
fn hash_regular_file_within_enforces_exact_read_byte_budget() {
    let dir = TempDir::new("budget");
    let big_path = dir.path().join("big.bin");
    fs::write(&big_path, vec![b'x'; 32]).unwrap();

    let total = AtomicU64::new(0);
    let mut buf = Vec::new();
    let err = hash_regular_file_within(
        File::open(&big_path).unwrap(),
        "big.bin",
        &total,
        16,
        &mut buf,
    )
    .unwrap_err();
    assert!(err.reason.contains("fingerprint limit"), "{err:?}");
    assert_eq!(total.load(Ordering::Relaxed), 0);

    let p1 = dir.path().join("p1.bin");
    let p2 = dir.path().join("p2.bin");
    let p3 = dir.path().join("p3.bin");
    fs::write(&p1, vec![b'a'; 10]).unwrap();
    fs::write(&p2, vec![b'b'; 10]).unwrap();
    fs::write(&p3, vec![b'c'; 5]).unwrap();

    let total2 = AtomicU64::new(0);
    let h1 = hash_regular_file_within(File::open(&p1).unwrap(), "p1.bin", &total2, 20, &mut buf)
        .unwrap();
    assert_eq!(h1, sha256_hex(&[b'a'; 10]));
    let h2 = hash_regular_file_within(File::open(&p2).unwrap(), "p2.bin", &total2, 20, &mut buf)
        .unwrap();
    assert_eq!(h2, sha256_hex(&[b'b'; 10]));
    assert_eq!(total2.load(Ordering::Relaxed), 20);

    let err2 = hash_regular_file_within(File::open(&p3).unwrap(), "p3.bin", &total2, 20, &mut buf)
        .unwrap_err();
    assert!(err2.reason.contains("fingerprint limit"), "{err2:?}");
    assert_eq!(total2.load(Ordering::Relaxed), 20);
}

#[test]
fn encode_link_target_preserves_utf8_and_distinguishes_invalid_utf8_bytes() {
    assert_eq!(encode_link_target(b"src/lib.rs"), "link:src/lib.rs");
    assert_eq!(encode_link_target(b"\xff\x01"), "link-hex:ff01");
    assert_eq!(encode_link_target(b"\xfe\x01"), "link-hex:fe01");
    assert_ne!(
        encode_link_target(b"\xff\x01"),
        encode_link_target(b"\xfe\x01")
    );
}

#[cfg(unix)]
#[test]
fn hash_all_paths_records_permission_denied_state_and_detects_recovery() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("permission-denied");
    let root = Root::of(dir.path().to_str().unwrap()).unwrap();
    fs::create_dir_all(dir.path().join("docs")).unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    let blocked = dir.path().join("docs/notes.md");
    let readable = dir.path().join("src/app.py");
    fs::write(&blocked, b"notes\n").unwrap();
    fs::write(&readable, b"value = 1\n").unwrap();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o000)).unwrap();
    if File::open(&blocked).is_ok() {
        // Running as root ignores mode 000; restore mode before exiting.
        fs::set_permissions(&blocked, fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }

    let paths = vec!["docs/notes.md".to_owned(), "src/app.py".to_owned()];
    let hashed = hash_all_paths(&root, &paths).unwrap();
    assert_eq!(
        hashed.get("docs/notes.md").map(String::as_str),
        Some("unreadable:permission-denied")
    );
    assert_eq!(hashed.get("src/app.py"), Some(&sha256_hex(b"value = 1\n")));

    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o644)).unwrap();
    let recovered = hash_all_paths(&root, &paths).unwrap();
    assert_eq!(
        recovered.get("docs/notes.md"),
        Some(&sha256_hex(b"notes\n"))
    );
    assert_ne!(recovered.get("docs/notes.md"), hashed.get("docs/notes.md"));
}
