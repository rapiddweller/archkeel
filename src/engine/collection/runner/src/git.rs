// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Git state and file inventory of a work tree (AD-406, AD-1870).
//!
//! Read `HEAD` and its ref directly, also for a linked work tree. A ref that no file proves is an
//! error. For the dirty state and the file inventory, call the fixed Git executable without `PATH`.

use crate::refusal::{refused, Refusal, RefusalKind};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(feature = "test-prep-count")]
use std::sync::atomic::AtomicUsize;

#[cfg(feature = "test-prep-count")]
static HEAD_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "test-prep-count")]
static DIRTY_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Number of `git::head` calls recorded under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn head_count() -> usize {
    crate::prep_counter::get(&HEAD_COUNT)
}

/// Number of `git::dirty` calls recorded under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn dirty_count() -> usize {
    crate::prep_counter::get(&DIRTY_COUNT)
}

/// The longest file of the Git directory that the core reads.
const MAX_GIT_FILE: u64 = 64 << 20;

#[cfg(not(windows))]
const GIT: &str = "/usr/bin/git";
#[cfg(windows)]
const GIT: &str = "C:/Program Files/Git/cmd/git.exe";

/// The work tree that contains the requested directory, including a linked work tree.
pub(crate) fn root(path: &Path) -> Result<PathBuf, String> {
    path.ancestors()
        .find(|path| path.join(".git").exists())
        .map(Path::to_path_buf)
        .ok_or_else(|| "the root is in no Git work tree".to_owned())
}

fn work_tree(root: &Path) -> Command {
    let mut command = Command::new(GIT);
    command.env_clear();
    // Keep normal user excludes and the system loader, but no Git redirection variable.
    for key in [
        "HOME",
        "USERPROFILE",
        "XDG_CONFIG_HOME",
        "SystemRoot",
        "SYSTEMROOT",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
        ])
        .arg("-C")
        .arg(root);
    command
}

/// Read the sole locally configured origin. Project files and shell Git overrides cannot set it.
pub(crate) fn origin(root: &Path) -> Option<String> {
    let output = work_tree(root)
        .args(["config", "--local", "--get-all", "remote.origin.url"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let mut urls = text.lines();
    let remote = urls.next()?;
    urls.next().is_none().then(|| remote.to_owned())
}

/// Read tracked and untracked changes through the fixed system executable, never PATH.
pub(crate) fn dirty(root: &Path) -> Result<bool, String> {
    #[cfg(feature = "test-prep-count")]
    crate::prep_counter::bump(&DIRTY_COUNT);
    let output = work_tree(root)
        .args(["status", "--porcelain=v1", "--untracked-files=normal"])
        .output()
        .map_err(|error| format!("cannot run the fixed Git executable: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cannot read the work tree state: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(!output.stdout.is_empty())
}

/// List tracked files and unignored untracked files through Git, with literal pathspec magic
/// supplied here. Paths and globs come from the contract; they cannot add Git options.
pub(crate) fn files(
    root: &Path,
    include: &[String],
    exclude: &[String],
) -> std::io::Result<Output> {
    work_tree(root)
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "--deduplicate",
            "-z",
            "--",
        ])
        .args(include.iter().map(|path| format!(":(glob){path}")))
        .args(exclude.iter().map(|path| format!(":(exclude,glob){path}")))
        .output()
}

/// The same tracked and unignored manifest paths for discovery and collection.
pub(crate) fn project_manifests(root: &Path, paths: &[String]) -> Result<Vec<String>, Refusal> {
    let listing = files(root, paths, &[])
        .map_err(|why| refused("config", format!("cannot list project manifests: {why}")))?;
    if !listing.status.success() || !listing.stderr.is_empty() {
        return Err(refused("config", "cannot list project manifests with Git"));
    }
    let names = std::str::from_utf8(&listing.stdout)
        .map_err(|_| refused("config", "a project manifest path is not UTF-8"))?;
    Ok(names.split_terminator('\0').map(str::to_owned).collect())
}

/// The commit id of `HEAD` of the repository that holds `root`.
pub(crate) fn head(root: &Path) -> Result<String, Refusal> {
    #[cfg(feature = "test-prep-count")]
    crate::prep_counter::bump(&HEAD_COUNT);
    git_directory(root)
        .and_then(read_head)
        .map_err(|reason| Refusal {
            kind: RefusalKind::GitHeadUnavailable,
            part: "git head",
            reason,
        })
}

fn read_head(git: PathBuf) -> Result<String, String> {
    let common = match small(&git.join("commondir")) {
        Some(text) => git.join(text.trim()),
        None => git.clone(),
    };
    let head = small(&git.join("HEAD")).ok_or("the Git directory has no HEAD")?;
    let head = head.trim_end_matches(['\n', '\r']);
    let Some(name) = head.strip_prefix("ref: ") else {
        return commit(head);
    };
    if !name.starts_with("refs/") || name.split('/').any(|part| part == ".." || part.is_empty()) {
        return Err(format!("HEAD names the unsafe ref {name}"));
    }
    for directory in [&git, &common] {
        if let Some(text) = small(&directory.join(name)) {
            return commit(text.trim_end_matches(['\n', '\r']));
        }
    }
    let packed = small(&common.join("packed-refs")).unwrap_or_default();
    for line in packed.lines() {
        if let Some((id, reference)) = line.split_once(' ') {
            if reference == name {
                return commit(id);
            }
        }
    }
    // HEAD names a branch that has no commit: a repository that was just created.
    Err(format!(
        "this Git repository has no commit yet (HEAD names {name}, which no commit made); \
commit once, or run with --root on a folder"
    ))
}

/// The Git directory of the repository that holds `root`: the first `.git` of the root or a
/// parent directory.
fn git_directory(root: &Path) -> Result<PathBuf, String> {
    for directory in root.ancestors() {
        let dot = directory.join(".git");
        if dot.is_dir() {
            return Ok(dot);
        }
        if dot.is_file() {
            let text = small(&dot).ok_or("the .git file cannot be read")?;
            let target = text
                .trim_end_matches(['\n', '\r'])
                .strip_prefix("gitdir: ")
                .ok_or("the .git file has no gitdir line")?;
            return Ok(directory.join(target));
        }
    }
    Err(format!("{} is in no Git repository", root.display()))
}

/// A commit id: 40 or 64 lowercase hexadecimal digits.
fn commit(text: &str) -> Result<String, String> {
    let hex = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if hex && matches!(text.len(), 40 | 64) {
        Ok(text.to_owned())
    } else {
        Err(format!("HEAD does not name a commit id: {text}"))
    }
}

/// The text of a small regular file, or `None`.
fn small(path: &Path) -> Option<String> {
    let data = fs::metadata(path).ok()?;
    if !data.is_file() || data.len() > MAX_GIT_FILE {
        return None;
    }
    fs::read_to_string(path).ok()
}

#[cfg(test)]
#[path = "../tests/unit/git_tests.rs"]
mod tests;
