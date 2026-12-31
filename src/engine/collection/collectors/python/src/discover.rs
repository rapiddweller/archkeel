// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The selected files of a scan, as `explore_scope.selected_paths` finds them.
//!
//! `Path.rglob("*.py")` yields each entry whose name ends with `.py`, a directory too, and enters
//! each directory that is not a symlink. A file under `__pycache__`, a file that resolves outside
//! the source tree and, when the scope leaves tests out, a test source (as written or as resolved)
//! is not selected. The order is the order of the path parts.
//!
//! What the walk cannot see soundly is an `Unseen` value, never a silent omission (AD-367): the
//! survey writes a gap for each one, so the scope that holds it cannot be PASS.

use std::collections::HashSet;

use archkeel_source::paths::join;
use archkeel_source::{Hidden, SourceTree};

/// A file or directory that the native walk cannot read soundly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unseen {
    /// A symlink to a missing file. Python selects a `.py` link too, and its read fails with
    /// `FileNotFoundError`; the survey writes that failure. A link to a stub or compiled module
    /// is a `foreign` file of the scope.
    Missing(String),
    /// A name that is not UTF-8. Python selects the file or walks the directory; the native
    /// collector writes a collection gap that names the path.
    NotUtf8(String),
    /// A selected file over `MAX_FILE_BYTES`, which the source tree does not read (AD-319).
    Oversized(String),
    /// A selected FIFO, socket or device. Python selects it and its read can block until the
    /// timeout; the native collector never reads it and writes a collection gap that names it.
    Special(String),
}

impl Unseen {
    /// The reason of the collection gap; `None` for `Missing`, whose gap is a parse failure.
    pub(crate) fn reason(&self, source_tree: &SourceTree) -> Option<String> {
        match self {
            Unseen::Missing(_) => None,
            Unseen::NotUtf8(path) => Some(format!("Source name is not UTF-8: {path}")),
            Unseen::Oversized(path) => source_tree.size_gap(path),
            Unseen::Special(path) => Some(format!("Source is not a regular file: {path}")),
        }
    }
}

/// The selected files of the roots, sorted by their parts, and what the walk cannot see.
pub(crate) struct Scope {
    pub selected: Vec<String>,
    pub tests: HashSet<String>,
    pub excluded: Vec<String>,
    pub unseen: Vec<Unseen>,
    /// The stub and compiled module files below the roots: the survey cannot read them as
    /// source, and Python can import them (AD-450).
    pub foreign: Vec<String>,
    /// The linked directories below the roots: Python follows them, the walk does not (AD-450).
    pub linked: Vec<String>,
}

/// The suffixes of a module file that the survey does not read: stubs, compiled modules and
/// `.pyw` sources, which Python imports and the survey does not select (AD-450).
const FOREIGN: [&str; 5] = [".pyi", ".so", ".pyd", ".pyc", ".pyw"];

/// The scope of the roots: the selected files and the unseen entries.
pub(crate) fn scope(
    source_tree: &mut SourceTree,
    roots: &[String],
    exclude_tests: bool,
    excluded_paths: &[String],
    code_index: bool,
) -> Scope {
    let mut found = Vec::new();
    let mut unseen = Vec::new();
    let mut foreign = Vec::new();
    let mut linked = Vec::new();
    for root in roots {
        let trimmed = root.trim_end_matches('/');
        if is_excluded_path(trimmed, excluded_paths) {
            continue;
        }
        if code_index && trimmed.ends_with(".py") && !source_tree.is_dir(root) {
            found.push(trimmed.to_owned());
            continue;
        }
        if !source_tree.is_dir(root) {
            continue;
        }
        let mut pending = vec![trimmed.to_owned()];
        while let Some(directory) = pending.pop() {
            let (files, directories) = source_tree.entries(&directory);
            let names = files.iter().chain(directories.iter());
            for name in names {
                place(join(&directory, name), &mut found, &mut foreign);
            }
            let children = directories
                .iter()
                .map(|name| join(&directory, name))
                .filter(|child| !is_excluded_path(child, excluded_paths));
            let (links, plain): (Vec<String>, Vec<String>) =
                children.partition(|child| SourceTree::is_link(source_tree, child));
            linked.extend(links);
            pending.extend(plain);
            hidden(
                source_tree,
                &directory,
                exclude_tests,
                excluded_paths,
                &mut unseen,
            );
        }
    }
    let mut excluded = Vec::new();
    let mut tests = HashSet::new();
    found.retain(|rel| {
        let Some(real) = source_tree.real(rel) else {
            return false;
        };
        if in_cache(rel) {
            return false;
        }
        let Some(test) = file_scope(rel, &real, excluded_paths) else {
            excluded.push(rel.clone());
            return false;
        };
        if test && exclude_tests {
            excluded.push(rel.clone());
            return false;
        }
        if test {
            tests.insert(rel.clone());
        }
        true
    });
    excluded.sort();
    excluded.dedup();
    foreign.retain(|rel| keep(source_tree, rel, exclude_tests, excluded_paths));
    for item in &unseen {
        if let Unseen::Missing(rel) = item {
            place(rel.clone(), &mut found, &mut foreign);
        }
    }
    found.sort_by(|left, right| left.split('/').cmp(right.split('/')));
    found.dedup();
    // AD-472: a stub beside its selected source module is no runtime module. Python imports the
    // `.py`, and a gap of that file holds the run when it does not read or parse.
    let sources: HashSet<&str> = found.iter().map(String::as_str).collect();
    foreign.retain(|rel| {
        !rel.strip_suffix('i')
            .is_some_and(|source| rel.ends_with(".pyi") && sources.contains(source))
    });
    foreign.sort();
    linked.retain(|rel| {
        !in_cache(rel)
            && !is_excluded_path(rel, excluded_paths)
            && !(exclude_tests && test_in_scope(rel, excluded_paths))
    });
    linked.sort();
    Scope {
        selected: found,
        tests,
        excluded,
        unseen,
        foreign,
        linked,
    }
}

/// Put a listed path into the source files or the stub and compiled module files.
fn place(rel: String, found: &mut Vec<String>, foreign: &mut Vec<String>) {
    if rel.ends_with(".py") {
        found.push(rel);
    } else if is_foreign(&rel) {
        foreign.push(rel);
    }
}

fn is_foreign(name: &str) -> bool {
    FOREIGN.iter().any(|suffix| name.ends_with(suffix))
}

/// The entries of `directory` that `SourceTree::entries` leaves out. A dangling `*.py` link is
/// selected, as `Path.rglob` and `_inside` select it. Python can also import a stub or compiled
/// module through a link, so such a link is not silent.
fn hidden(
    source_tree: &mut SourceTree,
    directory: &str,
    exclude_tests: bool,
    excluded_paths: &[String],
    out: &mut Vec<Unseen>,
) {
    for entry in source_tree.hidden_entries(directory) {
        let item = match entry {
            Hidden::Dangling(name) if name.ends_with(".py") || is_foreign(&name) => {
                let rel = join(directory, &name);
                if in_cache(&rel)
                    || is_excluded_path(&rel, excluded_paths)
                    || (exclude_tests && test_in_scope(&rel, excluded_paths))
                {
                    continue;
                }
                Unseen::Missing(rel)
            }
            Hidden::Special(name) if name.ends_with(".py") => {
                let rel = join(directory, &name);
                if !keep(source_tree, &rel, exclude_tests, excluded_paths) {
                    continue;
                }
                Unseen::Special(rel)
            }
            Hidden::NotUtf8 {
                name,
                directory: is_dir,
            } if is_dir || name.ends_with(".py") => {
                let rel = join(directory, &name);
                if is_excluded_path(&rel, excluded_paths) {
                    continue;
                }
                Unseen::NotUtf8(rel)
            }
            _ => continue,
        };
        out.push(item);
    }
}

/// `"__pycache__" in path.parts`: Python never selects a file there.
fn in_cache(rel: &str) -> bool {
    rel.split('/').any(|part| part == "__pycache__")
}

fn keep(
    source_tree: &mut SourceTree,
    rel: &str,
    exclude_tests: bool,
    excluded_paths: &[String],
) -> bool {
    !in_cache(rel)
        && source_tree
            .real(rel)
            .and_then(|real| file_scope(rel, &real, excluded_paths))
            .is_some_and(|test| !exclude_tests || !test)
}

fn file_scope(rel: &str, real: &str, excluded_paths: &[String]) -> Option<bool> {
    if is_excluded_path(rel, excluded_paths) || is_excluded_path(real, excluded_paths) {
        return None;
    }
    Some(test_in_scope(rel, excluded_paths) || test_in_scope(real, excluded_paths))
}

/// Match repository-relative path `rel` against configured `scan.exclude` entries or globs.
pub(crate) fn is_excluded_path(rel: &str, patterns: &[String]) -> bool {
    let norm = rel.trim_start_matches("./").trim_end_matches('/');
    if norm.is_empty() || patterns.is_empty() {
        return false;
    }
    patterns
        .iter()
        .map(|pat| pat.trim_start_matches("./").trim_end_matches('/'))
        .filter(|pat| !pat.is_empty())
        .any(|pat| matches_excluded_pattern(norm, pat))
}

fn matches_excluded_pattern(norm: &str, pat: &str) -> bool {
    if !pat.contains(['*', '?']) {
        return norm == pat
            || norm
                .strip_prefix(pat)
                .is_some_and(|rest| rest.starts_with('/'));
    }
    if glob_match(pat.as_bytes(), norm.as_bytes()) {
        return true;
    }
    if !pat.contains('/')
        && norm
            .rsplit('/')
            .next()
            .is_some_and(|base| glob_match(pat.as_bytes(), base.as_bytes()))
    {
        return true;
    }
    norm.match_indices('/')
        .any(|(idx, _)| glob_match(pat.as_bytes(), &norm.as_bytes()[..idx]))
}

fn glob_match(pat: &[u8], text: &[u8]) -> bool {
    if pat.is_empty() {
        return text.is_empty();
    }
    if pat.starts_with(b"**") {
        let rest = pat.strip_prefix(b"**/").unwrap_or(&pat[2..]);
        if glob_match(rest, text) {
            return true;
        }
        return !text.is_empty() && glob_match(pat, &text[1..]);
    }
    match pat[0] {
        b'*' => {
            glob_match(&pat[1..], text)
                || (!text.is_empty() && text[0] != b'/' && glob_match(pat, &text[1..]))
        }
        b'?' => !text.is_empty() && text[0] != b'/' && glob_match(&pat[1..], &text[1..]),
        ch => text.first() == Some(&ch) && glob_match(&pat[1..], &text[1..]),
    }
}

const TEST_PATTERNS: &str = include_str!("../../../../../../data/archkeel-python-tests.txt");

pub(crate) fn is_test_source(path: &str) -> bool {
    test_in_scope(path, &[])
}

/// The outer directory that makes a path a test source.
pub(crate) fn test_root(path: &str) -> Option<&str> {
    let mut end = 0;
    for (directory, _) in path.match_indices('/') {
        let component = &path[end..directory];
        if is_test_directory(component) {
            return Some(&path[..directory]);
        }
        end = directory + 1;
    }
    None
}

fn is_test_directory(name: &str) -> bool {
    TEST_PATTERNS
        .lines()
        .any(|row| row.strip_suffix('/') == Some(name))
}

/// Explicit exclusions replace the basename convention, never the test directory boundary.
pub(crate) fn test_in_scope(path: &str, excluded_paths: &[String]) -> bool {
    let mut parts = path
        .rsplit('/')
        .filter(|part| !part.is_empty() && *part != ".");
    let name = parts.next().unwrap_or_default();
    (excluded_paths.is_empty() && is_test_module(name)) || parts.any(is_test_directory)
}

/// A file basename that the default pytest collection recognizes.
pub(crate) fn is_test_module(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    TEST_PATTERNS
        .lines()
        .any(|row| !row.ends_with('/') && glob_match(row.as_bytes(), name.as_bytes()))
}

#[cfg(test)]
#[path = "../tests/unit/discover_tests.rs"]
mod tests;
