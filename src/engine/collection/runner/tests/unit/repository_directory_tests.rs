// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::FallbackDirectories as ContractDirectories;
use super::*;
use crate::repository::tests::scratch;

/// Codex #2507 P1. A contract read must run on a platform without the store lock; writes stay refused.
#[cfg(not(unix))]
#[test]
fn a_read_runs_unguarded_and_a_write_is_still_refused_without_the_lock() {
    let root = scratch("contract-guard");
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 5).unwrap();
    assert_eq!(files.guarded(|| 7), Ok(7));
    assert_eq!(files.exclusive(|| 7), Err(Unreadable));
    assert_eq!(files.write("a/node", b"x"), Err(Unreadable));
}

#[test]
fn listings_return_direct_paths_and_reads_charge_the_shared_byte_limit() {
    let root = scratch("contract-directories");
    fs::create_dir_all(root.join("child/subdir")).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join("child/a"), "123").unwrap();
    fs::write(root.join("child/b"), "456").unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 5).unwrap();
    assert_eq!(files.child_dirs(""), Ok(vec!["child".to_owned()]));
    assert_eq!(
        files.child_dirs("child"),
        Ok(vec!["child/subdir".to_owned()])
    );
    assert_eq!(files.read("child/missing"), Ok(None));
    assert_eq!(files.read("missing/nested/file"), Ok(None));
    assert_eq!(files.read("child/a/file"), Err(Unreadable));
    assert_eq!(files.read("child/a"), Ok(Some(b"123".to_vec())));
    assert_eq!(files.read("child/b"), Err(TooMany));
    assert_eq!(files.read("../escape"), Err(Escape));
    assert_eq!(files.read("child/subdir"), Err(Unreadable));
    files.entries_left.set(0);
    assert_eq!(files.child_dirs(""), Err(TooMany));
}

#[test]
#[cfg(unix)]
fn links_are_never_returned_as_directories_or_read_as_files() {
    let root = scratch("contract-dir-links");
    let outside = scratch("contract-outside");
    fs::create_dir(root.join("actual")).unwrap();
    fs::write(outside.join("file"), "outside").unwrap();
    fs::write(root.join("actual/file"), "inside").unwrap();
    std::os::unix::fs::symlink(outside.as_ref(), root.join("escape")).unwrap();
    std::os::unix::fs::symlink(root.join("actual"), root.join("alias")).unwrap();
    std::os::unix::fs::symlink(root.join("actual/file"), root.join("link")).unwrap();
    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    assert_eq!(files.child_dirs(""), Ok(vec!["actual".to_owned()]));
    assert_eq!(files.child_dirs("escape"), Err(Escape));
    assert_eq!(files.read("escape/file"), Err(Escape));
    assert_eq!(files.read("alias/file"), Err(Escape));
    assert_eq!(files.read("link"), Err(Escape));
}

#[test]
fn child_dirs_skips_only_dot_git_and_proven_cache_tag_directories() {
    use archkeel_source::paths::{CACHE_SIGNATURE, CACHE_TAG};

    let root = scratch("contract-dir-cache-tag");
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir_all(root.join(".venv/lib")).unwrap();
    fs::write(root.join(".venv").join(CACHE_TAG), CACHE_SIGNATURE).unwrap();
    fs::create_dir(root.join("empty_tag")).unwrap();
    fs::write(root.join("empty_tag").join(CACHE_TAG), "").unwrap();
    fs::create_dir(root.join("wrong_tag")).unwrap();
    fs::write(root.join("wrong_tag").join(CACHE_TAG), "Signature: 0000\n").unwrap();
    fs::create_dir(root.join("pyvenv_only")).unwrap();
    fs::write(root.join("pyvenv_only/pyvenv.cfg"), "").unwrap();
    fs::create_dir(root.join("app")).unwrap();
    #[cfg(unix)]
    {
        fs::create_dir(root.join("linked_tag")).unwrap();
        fs::write(root.join("real.tag"), CACHE_SIGNATURE).unwrap();
        std::os::unix::fs::symlink(
            root.join("real.tag"),
            root.join("linked_tag").join(CACHE_TAG),
        )
        .unwrap();
    }

    let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
    let mut dirs = files.child_dirs("").unwrap();
    dirs.sort();
    #[cfg(unix)]
    assert_eq!(
        dirs,
        vec!["app", "empty_tag", "linked_tag", "pyvenv_only", "wrong_tag"]
    );
    #[cfg(not(unix))]
    assert_eq!(dirs, vec!["app", "empty_tag", "pyvenv_only", "wrong_tag"]);
}
