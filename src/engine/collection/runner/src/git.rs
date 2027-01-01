// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Git state and file inventory of a work tree (AD-406, AD-1870).
//!
//! Read `HEAD` and its ref directly, also for a linked work tree. A ref that no file proves is an
//! error. For the dirty state and the file inventory, call the fixed Git executable without `PATH`.

use crate::refusal::{refused, Refusal, RefusalKind};
use crate::repository_root::{relative, MAX_ENTRIES};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

#[cfg(feature = "test-prep-count")]
use std::sync::atomic::AtomicUsize;

#[cfg(feature = "test-prep-count")]
static HEAD_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "test-prep-count")]
static DIRTY_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "test-prep-count")]
static LISTING_COUNT: AtomicUsize = AtomicUsize::new(0);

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

/// Number of full `git::listing` calls recorded under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn listing_count() -> usize {
    crate::prep_counter::get(&LISTING_COUNT)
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
    // Trace2 reads Git configuration even when it inherits no environment.
    command.env_clear().envs([
        ("GIT_TRACE2", "0"),
        ("GIT_TRACE2_PERF", "0"),
        ("GIT_TRACE2_EVENT", "0"),
    ]);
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

const STORY_EXCLUDE: &str = ".archkeel/stories/*.story.json";
const DRAFT_PATH: &str = ".archkeel.draft.json";

/// The files that Git lists for the work tree: tracked files and untracked files that Git
/// does not ignore. One listing serves the digest and every collector of a run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitListing {
    paths: Arc<BTreeSet<String>>,
    gitlinks: Arc<BTreeSet<String>>,
    pub(crate) installed: std::collections::BTreeMap<&'static str, Arc<BTreeSet<String>>>,
    warning: Option<Arc<str>>,
    diagnostics: Arc<[u8]>,
}

impl GitListing {
    #[cfg(test)]
    pub(crate) fn from_paths(paths: BTreeSet<String>) -> Self {
        Self {
            paths: Arc::new(paths),
            gitlinks: Arc::default(),
            installed: Default::default(),
            warning: None,
            diagnostics: Arc::default(),
        }
    }

    /// The listed paths, shared without a copy.
    pub(crate) fn shared(&self) -> Arc<BTreeSet<String>> {
        Arc::clone(&self.paths)
    }

    /// Only ignored files. Tracked and ordinary untracked files already have a digest.
    pub(crate) fn installed(&self, root: &Path, directory: &str) -> Result<Vec<String>, Refusal> {
        let output = work_tree(root)
            .args(["ls-files", "--others", "--ignored", "--exclude-standard"])
            .args(["-z", "--", &format!(":(glob)**/{directory}/**")])
            .output();
        let paths = listed(output, &self.diagnostics)?;
        if paths.len() > MAX_ENTRIES || !paths.iter().all(|p| relative(p)) {
            return Err(refused("collector", "invalid installed file inventory"));
        }
        Ok(paths)
    }

    pub(crate) fn extended(&self, extra: Vec<String>) -> Arc<BTreeSet<String>> {
        let mut paths = self.shared();
        if !extra.is_empty() {
            Arc::make_mut(&mut paths).extend(extra);
        }
        paths
    }

    /// The listed repository-relative paths, sorted.
    pub(crate) fn paths(&self) -> &BTreeSet<String> {
        &self.paths
    }

    /// True when `dir` holds a tracked or unignored `.archkeel.json`, or is/touches a gitlink
    /// submodule (`git ls-files --cached --stage` reports mode `160000`).
    pub(crate) fn keeps_contract_dir(&self, dir: &str) -> bool {
        let pfx = format!("{dir}/");
        self.gitlinks.contains(dir)
            || dir
                .match_indices('/')
                .any(|(i, _)| self.gitlinks.contains(&dir[..i]))
            || self
                .gitlinks
                .range(pfx.clone()..)
                .next()
                .is_some_and(|p| p.starts_with(&pfx))
            || self
                .paths
                .range(pfx.clone()..)
                .take_while(|p| p.starts_with(&pfx))
                .any(|p| is_contract_node(p))
    }

    /// A bounded summary of Git's diagnostics when it lists files.
    pub(crate) fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// The listing for the search of projects. A project that Git did not list has no other sign,
    /// so each warning of Git refuses the search.
    pub(crate) fn for_projects(&self) -> Result<Self, Refusal> {
        if self.warning.is_some() {
            return Err(refused("config", "cannot list project files with Git"));
        }
        Ok(self.clone())
    }
}

/// The one full listing of a run.
pub(crate) fn listing(root: &Path) -> Result<GitListing, Refusal> {
    #[cfg(feature = "test-prep-count")]
    crate::prep_counter::bump(&LISTING_COUNT);
    // A root in no repository refuses as `git head`, whichever Git step a run takes first.
    git_directory(root).map_err(head_unavailable)?;
    let listing = files(root, &[], &[STORY_EXCLUDE.to_owned()])
        .map_err(|why| refused("collector", format!("cannot list source files: {why}")))?;
    if !listing.status.success() {
        return Err(refused("collector", "cannot list source files with Git"));
    }
    if let Some(directory) = unread_directory(&listing.stderr) {
        return Err(refused(
            "collector",
            format!("Git cannot read the directory {directory}, so the listing misses its files"),
        ));
    }
    let mut paths = BTreeSet::new();
    for raw in listing
        .stdout
        .split(|&b| b == 0)
        .filter(|raw| !raw.is_empty())
    {
        let text = std::str::from_utf8(raw)
            .map_err(|_| refused("collector", "a Git source path is not UTF-8"))?;
        if !relative(text) {
            return Err(refused(
                "collector",
                format!("snapshot path leaves the project root: {text}"),
            ));
        }
        if text != DRAFT_PATH {
            paths.insert(text.to_owned());
        }
    }
    let gitlinks = gitlinks(root)?;
    Ok(GitListing {
        paths: Arc::new(paths),
        gitlinks,
        installed: Default::default(),
        warning: listing_warning(&listing.stderr),
        diagnostics: listing.stderr.into(),
    })
}

/// Authoritative tracked submodule gitlinks (mode `160000`) from the Git index only.
fn gitlinks(root: &Path) -> Result<Arc<BTreeSet<String>>, Refusal> {
    let out = work_tree(root)
        .args(["ls-files", "--cached", "--stage", "-z"])
        .output();
    let links = listed(out, &[])?
        .into_iter()
        .filter_map(|row| {
            let (_, path) = row.strip_prefix("160000 ")?.split_once('\t')?;
            relative(path).then(|| path.to_owned())
        })
        .collect();
    Ok(Arc::new(links))
}

/// Keep the same summary when Git writes the same warnings in a different order.
fn listing_warning(stderr: &[u8]) -> Option<Arc<str>> {
    const SHOWN_LINES: usize = 5;
    if stderr.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(stderr);
    let mut lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    lines.sort_unstable();
    lines.truncate(SHOWN_LINES);
    let shown = lines.join("\n");
    let warning = if total > SHOWN_LINES {
        format!("{shown}\n{total} Git warning lines in total.")
    } else {
        shown
    };
    Some(warning.into())
}

/// Git skips a directory that it cannot open, writes this warning and still exits with 0. Another
/// warning can also change the list: an unreadable nested ignore file can hold the exception that
/// shows an untracked file. `GitListing::for_projects` refuses on each warning.
/// `work_tree` clears the locale, so Git writes the untranslated text.
const UNREAD_DIRECTORY: &str = "warning: could not open directory '";

/// The first directory that a listing skipped, from the stderr of `ls-files`.
fn unread_directory(stderr: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stderr).lines().find_map(|line| {
        let rest = line.strip_prefix(UNREAD_DIRECTORY)?;
        Some(
            rest.split_once("': ")
                .map_or(rest, |(path, _)| path)
                .to_owned(),
        )
    })
}

/// True when Git ignores `path` (or `check-ignore` cannot prove it is unignored).
pub(crate) fn ignored(root: &Path, path: &str) -> bool {
    work_tree(root)
        .args(["check-ignore", "-q", "--no-index", "--"])
        .arg(path)
        .status()
        .map_or(true, |status| status.code() != Some(1))
}

pub(crate) fn is_contract_node(path: &str) -> bool {
    path == ".archkeel.json" || path.ends_with("/.archkeel.json")
}

/// The same tracked and unignored project paths for discovery and collection.
pub(crate) fn project_files(root: &Path, paths: &[String]) -> Result<Vec<String>, Refusal> {
    listed(files(root, paths, &[]), &[])
}

fn listed(output: std::io::Result<Output>, known: &[u8]) -> Result<Vec<String>, Refusal> {
    let listing =
        output.map_err(|why| refused("config", format!("cannot list project files: {why}")))?;
    // Only the canonical listing can carry a warning into the collection gaps.
    if !listing.status.success() || (!listing.stderr.is_empty() && listing.stderr != known) {
        return Err(refused("config", "cannot list project files with Git"));
    }
    let names = std::str::from_utf8(&listing.stdout)
        .map_err(|_| refused("config", "a project file path is not UTF-8"))?;
    Ok(names.split_terminator('\0').map(str::to_owned).collect())
}

/// The commit id of `HEAD` of the repository that holds `root`.
pub(crate) fn head(root: &Path) -> Result<String, Refusal> {
    #[cfg(feature = "test-prep-count")]
    crate::prep_counter::bump(&HEAD_COUNT);
    git_directory(root)
        .and_then(read_head)
        .map_err(head_unavailable)
}

fn head_unavailable(reason: String) -> Refusal {
    Refusal {
        kind: RefusalKind::GitHeadUnavailable,
        part: "git head",
        reason,
    }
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
