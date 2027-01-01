// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::UnixDirectories as ContractDirectories;
use super::*;
use crate::repository::tests::scratch;
#[cfg(target_os = "linux")]
use std::ffi::OsStr;
use std::fs;
#[cfg(target_os = "linux")]
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;

#[test]
#[cfg(target_os = "linux")]
fn non_utf8_files_do_not_block_directory_discovery() {
    let root = scratch("contract-non-utf8-file");
    fs::write(root.join(OsStr::from_bytes(b"file-\xff")), b"data").unwrap();
    fs::create_dir(root.join("child")).unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    assert_eq!(files.child_dirs(""), Ok(vec!["child".to_owned()]));
}

#[test]
#[cfg(target_os = "linux")]
fn non_utf8_directories_are_not_silently_omitted() {
    let root = scratch("contract-non-utf8-directory");
    fs::create_dir(root.join(OsStr::from_bytes(b"dir-\xff"))).unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    assert_eq!(files.child_dirs(""), Err(Unreadable));
}

#[test]
fn root_handle_does_not_follow_a_replacement() {
    let holder = scratch("contract-handle-root");
    let root = holder.join("repo");
    let outside = scratch("contract-handle-outside");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("node"), "inside").unwrap();
    fs::write(outside.join("node"), "outside").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let moved = holder.join("moved");
    fs::rename(&root, &moved).unwrap();
    symlink(&outside, &root).unwrap();
    assert_eq!(files.read("node"), Ok(Some(b"inside".to_vec())));
}

#[test]
fn reads_and_listings_share_their_budgets() {
    let root = scratch("contract-handle-budget");
    fs::create_dir(root.join("child")).unwrap();
    fs::write(root.join("child/a"), "123").unwrap();
    fs::write(root.join("child/b"), "456").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 5).unwrap();
    assert_eq!(files.child_dirs(""), Ok(vec!["child".to_owned()]));
    assert_eq!(files.read("child/missing"), Ok(None));
    assert_eq!(files.read("child/a"), Ok(Some(b"123".to_vec())));
    assert_eq!(files.read("child/b"), Err(TooMany));
    files.entries_left.set(0);
    assert_eq!(files.child_dirs(""), Err(TooMany));
}

#[test]
fn directory_and_file_links_are_refused() {
    let root = scratch("contract-handle-links");
    let outside = scratch("contract-handle-links-outside");
    fs::write(outside.join("node"), "outside").unwrap();
    symlink(&outside, root.join("alias")).unwrap();
    symlink(outside.join("node"), root.join("node")).unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    assert_eq!(files.read("alias/node"), Err(Escape));
    assert_eq!(files.read("node"), Err(Escape));
    assert_eq!(files.read("../node"), Err(Escape));
    assert!(files.child_dirs("").unwrap().is_empty());
}

#[test]
fn replacing_an_open_child_does_not_redirect_its_handle() {
    let root = scratch("contract-handle-child");
    let outside = scratch("contract-handle-child-outside");
    fs::create_dir(root.join("child")).unwrap();
    fs::write(root.join("child/node"), "inside").unwrap();
    fs::write(outside.join("node"), "outside").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let child = files.directory("child").unwrap();
    fs::rename(root.join("child"), root.join("moved")).unwrap();
    symlink(&outside, root.join("child")).unwrap();
    let fd = openat(
        &child,
        "node",
        OFlags::RDONLY | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .unwrap();
    let mut contents = String::new();
    File::from(fd).read_to_string(&mut contents).unwrap();
    assert_eq!(contents, "inside");
    assert_eq!(files.read("child/node"), Err(Escape));
}

#[test]
fn child_dirs_skips_only_dot_git_and_proven_cache_tag_directories() {
    use archkeel_source::paths::{CACHE_SIGNATURE, CACHE_TAG};

    let root = scratch("contract-handle-cache-tag");
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir_all(root.join(".venv/lib")).unwrap();
    fs::write(root.join(".venv").join(CACHE_TAG), CACHE_SIGNATURE).unwrap();
    fs::create_dir(root.join("empty_tag")).unwrap();
    fs::write(root.join("empty_tag").join(CACHE_TAG), "").unwrap();
    fs::create_dir(root.join("wrong_tag")).unwrap();
    fs::write(root.join("wrong_tag").join(CACHE_TAG), "Signature: 0000\n").unwrap();
    fs::create_dir(root.join("linked_tag")).unwrap();
    fs::write(root.join("real.tag"), CACHE_SIGNATURE).unwrap();
    symlink(
        root.join("real.tag"),
        root.join("linked_tag").join(CACHE_TAG),
    )
    .unwrap();
    fs::create_dir(root.join("untagged_venv")).unwrap();
    fs::create_dir(root.join("pyvenv_only")).unwrap();
    fs::write(root.join("pyvenv_only/pyvenv.cfg"), "").unwrap();
    fs::create_dir(root.join("datamimic_ee")).unwrap();

    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let mut dirs = files.child_dirs("").unwrap();
    dirs.sort();
    assert_eq!(
        dirs,
        vec![
            "datamimic_ee",
            "empty_tag",
            "linked_tag",
            "pyvenv_only",
            "untagged_venv",
            "wrong_tag",
        ]
    );
}

#[test]
fn an_open_child_that_moves_outside_the_repository_before_the_rename_refuses_the_write() {
    let holder = scratch("contract-write-move");
    let root = holder.join("repo");
    let outside = holder.join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::create_dir(root.join("child")).unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let moved = files.write_with(
        "child/node",
        b"outside",
        Some(Fault::BeforeCheck(&|| {
            fs::rename(root.join("child"), outside.join("child")).unwrap();
        })),
    );
    assert_eq!(moved, Err(Escape));
    assert!(
        !outside.join("child/node").exists(),
        "the file was renamed outside"
    );
    let leftovers: Vec<_> = fs::read_dir(outside.join("child")).unwrap().collect();
    assert!(
        leftovers.is_empty(),
        "the temporary file stays in the moved directory: {leftovers:?}"
    );
}

#[test]
fn a_directory_moved_after_the_check_is_reported_after_the_rename_never_as_a_success() {
    let holder = scratch("contract-write-after");
    let root = holder.join("repo");
    let outside = holder.join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::create_dir(root.join("child")).unwrap();
    fs::write(root.join("keep"), "kept").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let moved = files.write_with(
        "child/node",
        b"data",
        Some(Fault::BeforeRename(&|| {
            fs::rename(root.join("child"), outside.join("child")).unwrap()
        })),
    );
    assert_eq!(moved, Err(Misplaced));
    // The file went to the moved directory, outside the root; the root has nothing of it.
    assert_eq!(fs::read(outside.join("child/node")).unwrap(), b"data");
    assert!(!root.join("child").exists());
    assert_eq!(fs::read(root.join("keep")).unwrap(), b"kept");
    let names: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
}

#[test]
fn a_root_that_is_replaced_by_a_link_before_the_rename_refuses_the_write() {
    let holder = scratch("contract-write-root");
    let root = holder.join("repo");
    let outside = holder.join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let moved = files.write_with(
        "node",
        b"x",
        Some(Fault::BeforeCheck(&|| {
            fs::rename(&root, holder.join("moved")).unwrap();
            symlink(&outside, &root).unwrap();
        })),
    );
    assert_eq!(moved, Err(Escape));
    assert!(!outside.join("node").exists());
}

#[test]
fn a_target_that_changes_between_the_read_and_the_rename_refuses_the_write() {
    let root = scratch("contract-write-target");
    fs::write(root.join("node"), "one").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let moved = files.write_with(
        "node",
        b"mine",
        Some(Fault::BeforeCheck(&|| {
            fs::write(root.join("node"), "another writer").unwrap()
        })),
    );
    assert_eq!(moved, Err(Changed));
    assert_eq!(fs::read(root.join("node")).unwrap(), b"another writer");
}

fn name_below(root: &std::path::Path, path: &std::path::Path) -> String {
    path.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn read_if_file(path: &std::path::Path) -> Option<Vec<u8>> {
    path.is_file().then(|| fs::read(path).unwrap())
}

/// Every directory and file below `root`, with the bytes of each file.
fn tree_of(root: &std::path::Path) -> Vec<(String, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let paths: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        for path in paths {
            let bytes = read_if_file(&path);
            found.push((name_below(root, &path), bytes.clone()));
            pending.extend(bytes.is_none().then_some(path));
        }
    }
    found.sort();
    found
}

#[test]
fn a_failed_data_write_leaves_the_tree_exactly_as_it_was() {
    let root = scratch("contract-write-full-disk");
    fs::create_dir_all(root.join("a")).unwrap();
    fs::write(root.join("a/keep"), "kept").unwrap();
    fs::write(root.join(".node.tmp-1"), "an old temporary").unwrap();
    let before = tree_of(&root);
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    // The directories `a/b/c` below the existing `a` are made, the temporary file is made, the data write fails.
    let failed = files.write_with("a/b/c/node", b"data", Some(Fault::Write));
    assert_eq!(failed, Err(Unreadable));
    assert_eq!(
        tree_of(&root),
        before,
        "refused is told only when the tree is byte-identical"
    );
}

#[test]
fn a_failure_that_cannot_be_undone_is_not_a_refusal() {
    let root = scratch("contract-write-undo");
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let stranger = || {
        fs::write(root.join("made/stranger"), "x").unwrap();
        fs::write(root.join("made/node"), "another writer").unwrap();
    };
    // The target changes after the directory was made (the write fails with `Changed`), and another
    // process has put a file into the new directory: the writer cannot remove it, so it says so.
    let failed = files.write_with("made/node", b"data", Some(Fault::BeforeCheck(&stranger)));
    assert_eq!(failed, Err(Residue));
    assert!(
        root.join("made/stranger").exists(),
        "a file of another process is never removed"
    );
}

#[test]
fn a_stale_temporary_does_not_block_a_write_and_is_removed() {
    let root = scratch("contract-write-stale");
    fs::write(root.join(".node.tmp-1"), "left by a crash").unwrap();
    fs::write(root.join(".node.tmp-4242-0-0"), "left by a crash").unwrap();
    fs::write(root.join(".other.tmp-1"), "another file").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    files.write("node", b"new").unwrap();
    assert_eq!(fs::read(root.join("node")).unwrap(), b"new");
    let mut names: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [".other.tmp-1", "node"]);
}

/// One writer of the lock test: it notes when it holds the lock and, if first, keeps it for a while.
fn hold_the_lock(text: &str, order: &std::sync::Mutex<Vec<&'static str>>, first: bool) {
    let files = ContractDirectories::new(Root::of(text).unwrap(), 1024).unwrap();
    files
        .exclusive(|| {
            order
                .lock()
                .unwrap()
                .push(if first { "first in" } else { "second in" });
            if first {
                std::thread::sleep(std::time::Duration::from_millis(300));
                order.lock().unwrap().push("first out");
            }
        })
        .unwrap();
}

#[test]
fn the_lock_is_exclusive_and_creates_no_file() {
    let root = scratch("contract-write-lock");
    let text = root.to_str().unwrap().to_owned();
    let order = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        scope.spawn(|| hold_the_lock(&text, &order, true));
        std::thread::sleep(std::time::Duration::from_millis(100));
        scope.spawn(|| hold_the_lock(&text, &order, false));
    });
    assert_eq!(
        *order.lock().unwrap(),
        ["first in", "first out", "second in"]
    );
    let count = fs::read_dir(&root).unwrap().count();
    assert_eq!(count, 0, "the lock creates nothing in the repository");
}

#[test]
fn a_guarded_read_runs_under_the_lock_and_creates_no_file() {
    let root = scratch("contract-read-guard");
    let text = root.to_str().unwrap().to_owned();
    let files = ContractDirectories::new(Root::of(&text).unwrap(), 1024).unwrap();
    let second_ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = second_ran.clone();
    let second = std::sync::Mutex::new(None);
    let held = files.guarded(|| {
        // Another store of the same root must wait while this read runs.
        let path = text.clone();
        *second.lock().unwrap() = Some(std::thread::spawn(move || {
            let other = ContractDirectories::new(Root::of(&path).unwrap(), 1024).unwrap();
            let done = other.guarded(|| ());
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            done
        }));
        std::thread::sleep(std::time::Duration::from_millis(200));
        (second_ran.load(std::sync::atomic::Ordering::SeqCst), 7)
    });
    assert_eq!(
        held,
        Ok((false, 7)),
        "the second reader waits for the first"
    );
    let joined = second.lock().unwrap().take().unwrap().join().unwrap();
    assert_eq!(joined, Ok(()));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
}

#[test]
fn a_write_replaces_a_file_and_creates_directories_without_leaving_a_temporary_file() {
    let root = scratch("contract-write");
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    files.write("a/b/.archkeel.json", b"one").unwrap();
    files.write("a/b/.archkeel.json", b"two").unwrap();
    assert_eq!(fs::read(root.join("a/b/.archkeel.json")).unwrap(), b"two");
    let names: Vec<_> = fs::read_dir(root.join("a/b"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
}

#[test]
fn a_write_refuses_an_escape_and_does_not_follow_a_link() {
    let root = scratch("contract-write-link");
    let outside = scratch("contract-write-outside");
    symlink(&outside, root.join("link")).unwrap();
    fs::write(outside.join("target"), b"keep").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    for path in ["../x", "a/../x", "/abs", "link/target", "a\\b", ""] {
        assert!(files.write(path, b"bad").is_err(), "{path}");
    }
    assert_eq!(fs::read(outside.join("target")).unwrap(), b"keep");
    // A link in the place of the file is replaced by a file; the link target is not written.
    symlink(outside.join("target"), root.join("node.json")).unwrap();
    files.write("node.json", b"new").unwrap();
    assert_eq!(fs::read(outside.join("target")).unwrap(), b"keep");
    assert_eq!(fs::read(root.join("node.json")).unwrap(), b"new");
}

#[test]
fn read_distinguishes_absent_parent_from_unreadable_and_non_directory_parent() {
    use std::os::unix::fs::PermissionsExt;

    let root = scratch("contract-read-parent");
    fs::write(root.join("file_as_dir"), b"x").unwrap();
    let closed = root.join("closed");
    fs::create_dir(&closed).unwrap();
    fs::write(closed.join("node"), b"hidden").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    assert_eq!(files.read("missing/nested/node"), Ok(None));
    assert_eq!(files.read("file_as_dir/node"), Err(Escape));
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let closed_read = files.read("closed/node");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(closed_read, Err(Unreadable));
}
