// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

// A repository that has a HEAD and no commit says so, with what to do (a first run of a user).
#[test]
fn a_repository_without_a_commit_says_so_and_what_to_do() {
    let root = crate::repository::tests::scratch("nocommit");
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let refusal = head(&root).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::GitHeadUnavailable);
    let why = refusal.reason;
    assert!(
        why.starts_with("this Git repository has no commit yet"),
        "{why}"
    );
    assert!(
        why.contains("commit once, or run with --root on a folder"),
        "{why}"
    );
    assert!(!why.contains("is in no file of the Git directory"));
}
