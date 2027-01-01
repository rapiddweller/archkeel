// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_large_git_warning_has_a_bounded_summary_in_stable_order() {
    let lines: Vec<_> = (0..1500)
        .map(|index| format!("warning: cannot read folder-{index:04}/.gitignore"))
        .collect();
    let forward = lines.join("\n");
    let reverse = lines.iter().rev().cloned().collect::<Vec<_>>().join("\n");
    let summary = listing_warning(forward.as_bytes()).unwrap();
    assert_eq!(listing_warning(reverse.as_bytes()).unwrap(), summary);
    assert_eq!(summary.lines().count(), 6);
    assert!(summary.contains("folder-0000/.gitignore"));
    assert!(summary.ends_with("1500 Git warning lines in total."));
}

#[test]
fn an_installed_listing_may_only_repeat_the_full_inventory_warning() {
    let known = b"a\nb\nc\nd\ne\nf\n";
    let other = b"a\nb\nc\nd\ne\ng\n";
    assert_eq!(listing_warning(known), listing_warning(other));
    let output = Output {
        status: std::process::ExitStatus::default(),
        stdout: b"node_modules/pkg/index.ts\0".to_vec(),
        stderr: known.to_vec(),
    };
    assert!(listed(Ok(output.clone()), other).is_err());
    assert!(listed(Ok(output.clone()), &[]).is_err());
    assert_eq!(
        listed(Ok(output), known).unwrap(),
        ["node_modules/pkg/index.ts"]
    );
}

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

#[cfg(unix)]
fn listed_repository(label: &str) -> crate::repository::tests::Scratch {
    let root = crate::repository::tests::scratch(label);
    let status = Command::new(GIT)
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    fs::write(root.join("a.py"), "").unwrap();
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/b.py"), "").unwrap();
    root
}

// #3013: Git skips a directory that it cannot open and exits with 0. The listing must refuse,
// because a collector that reads only the listing would miss the files without a gap.
#[cfg(unix)]
#[test]
fn a_directory_that_git_cannot_read_refuses_the_listing() {
    use std::os::unix::fs::PermissionsExt;
    let root = listed_repository("unread-directory");
    let closed = root.join("sub");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let listed = listing(&root);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    let refusal = listed.unwrap_err();
    assert_eq!(refusal.part, "collector");
    assert_eq!(
        refusal.reason,
        "Git cannot read the directory sub/, so the listing misses its files"
    );
}

// The listing keeps known paths and the warning, even if Git lists every file in this fixture.
#[cfg(unix)]
#[test]
fn a_git_warning_that_drops_no_file_keeps_the_listing() {
    use std::os::unix::fs::PermissionsExt;
    let root = listed_repository("unread-ignore");
    let ignore = root.join("sub/.gitignore");
    fs::write(&ignore, "b.py\n").unwrap();
    fs::set_permissions(&ignore, fs::Permissions::from_mode(0o000)).unwrap();
    let raw = files(&root, &[], &[]).unwrap();
    let listed = listing(&root);
    fs::set_permissions(&ignore, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!raw.stderr.is_empty(), "Git warns about the ignore file");
    let listed = listed.unwrap();
    assert!(listed.warning().unwrap().contains("sub/.gitignore"));
    let paths = listed.paths();
    assert!(
        paths.contains("a.py") && paths.contains("sub/b.py"),
        "{paths:?}"
    );
}

#[test]
fn ignored_fails_closed_when_git_cannot_prove_unignored() {
    let base = crate::repository::tests::scratch("git-ignored-fail-closed");
    assert!(ignored(&base.join("does-not-exist"), "a/.archkeel.json"));
}
