// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Every read of the source tree goes through here, as through `config.Snapshot`.
//!
//! A read is contained and digested, and the file is never executed. A path that leaves the
//! source tree, by name or by symlink, is never read.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use archkeel_facts::envelope::FileFact;
use archkeel_facts::identity::sha256_hex;
use archkeel_text::line_count;

use crate::paths::{is_outside, join, normpath};
use crate::read_scope::{can_be_directory, Listed, ReadScope};

use crate::bounded::{self, Miss};

const OUTSIDE: &str = "Resolver input outside snapshot";
const SYMLINK: &str = "Resolver symlink outside snapshot";
const CHANGED: &str = "SourceTree input changed during collection";
/// The largest file that the collector reads, including generated source (AD-319, AD-420).
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// A directory entry that a collector cannot read soundly (`SourceTree::hidden_entries`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hidden {
    /// A symlink whose target does not exist. Under the Git inventory: a listed link whose target
    /// is inside the repository and not listed, missing or ignored by Git alike (#3013).
    Dangling(String),
    /// A name that is not UTF-8, written with replacement characters.
    NotUtf8 {
        /// The name of the entry, written with replacement characters.
        name: String,
        /// True when the entry is a directory.
        directory: bool,
    },
    /// An entry inside the source tree that is neither a file nor a directory: a FIFO, a socket or a
    /// device. A read of it can block, so no collector reads it.
    Special(String),
}

struct ReadInput {
    digest: String,
    selected: bool,
    lines: Option<u64>,
}

impl ReadInput {
    fn new(digest: String, selected: bool, raw: &[u8]) -> Self {
        Self {
            digest,
            selected,
            lines: std::str::from_utf8(raw).ok().map(line_count),
        }
    }
}

/// A read-only view of one source tree that every collector reads through, so that all collectors see the same files.
pub struct SourceTree {
    root: PathBuf,
    scope: ReadScope,
    // The directories above the root, which the format lookup must also cover.
    depth: usize,
    inputs: BTreeMap<String, ReadInput>,
    captured: HashMap<String, Vec<u8>>,
    // The source tree does not change during one collection, so each real path is looked up once.
    reals: HashMap<String, Option<String>>,
    oversized: BTreeSet<String>,
    // The directories that a walk without links reached from a checked scan root (`listing.rs`).
    walked: HashSet<String>,
    /// Problems become collection gaps.
    pub problems: BTreeSet<String>,
    // Listed links whose target leaves the repository, or that form a cycle or a chain over
    // the link limit (D1, case C).
    refused: BTreeSet<String>,
    // Listed links whose target is inside the repository and not listed (D1, case B).
    unlisted: BTreeSet<String>,
}

impl SourceTree {
    /// Open a source tree whose root must be a directory and not a symbolic link.
    pub fn open_root(root: &str) -> Result<Self, String> {
        let link = fs::symlink_metadata(root).is_ok_and(|found| found.file_type().is_symlink());
        if link {
            return Err("snapshot root must not be a symlink".to_owned());
        }
        match fs::metadata(root) {
            Ok(found) if found.is_dir() => Ok(Self::new(root)),
            Ok(_) => Err("snapshot root is not a directory".to_owned()),
            Err(error) => Err(format!("cannot resolve snapshot root: {error}")),
        }
    }

    /// Opens the view of the whole tree at `root`, for a tree that no evidence key covers.
    pub fn new(root: &str) -> Self {
        Self::scoped(root, ReadScope::Whole)
    }

    /// Opens the view of the tree at `root`; a collector reads only the paths of `scope`.
    pub fn scoped(root: &str, scope: ReadScope) -> Self {
        let root = fs::canonicalize(root).unwrap_or_else(|_| PathBuf::from(root));
        let depth = root
            .to_string_lossy()
            .split(std::path::MAIN_SEPARATOR)
            .count()
            - 1;
        Self {
            root,
            scope,
            depth,
            inputs: BTreeMap::new(),
            captured: HashMap::new(),
            reals: HashMap::new(),
            oversized: BTreeSet::new(),
            walked: HashSet::new(),
            problems: BTreeSet::new(),
            refused: BTreeSet::new(),
            unlisted: BTreeSet::new(),
        }
    }

    /// `SourceTree.depth`: the number of directories above the root.
    pub fn depth(&self) -> usize {
        self.depth
    }

    fn absolute(&self, rel: &str) -> PathBuf {
        let mut path = self.root.clone();
        for part in normpath(rel).split('/').filter(|part| *part != ".") {
            if part == ".." {
                path.pop();
            } else {
                path.push(part);
            }
        }
        path
    }

    /// The real path of an existing entry, relative to the source tree; `None` when absent or escaping.
    ///
    /// A path outside the read scope is not looked up on disk.
    pub fn real(&mut self, rel: &str) -> Option<String> {
        if is_outside(rel) || !self.scope.names(rel) {
            return None;
        }
        if let Some(known) = self.reals.get(rel) {
            return known.clone();
        }
        let real = match self.scope {
            ReadScope::Whole => self.real_on_disk(rel),
            ReadScope::Inventory(_) => match self.scope.resolve(&self.root, rel) {
                Listed::Path(real) => Some(real),
                Listed::Absent => None,
                Listed::Unlisted => {
                    self.unlisted.insert(normpath(rel));
                    None
                }
                Listed::Escapes => {
                    self.refused.insert(normpath(rel));
                    None
                }
            },
        };
        self.reals.insert(rel.to_owned(), real.clone());
        real
    }

    /// The real path of `rel` in the whole tree; a link out of the root is a problem.
    fn real_on_disk(&mut self, rel: &str) -> Option<String> {
        let real = fs::canonicalize(self.absolute(rel)).ok()?;
        match real.strip_prefix(&self.root) {
            Ok(inside) => Some(relative_text(inside)),
            Err(_) => {
                self.problems.insert(SYMLINK.to_owned());
                None
            }
        }
    }

    /// The real path of `rel` when it resolves to an entry of the read scope, as a file or as a
    /// directory.
    fn in_scope(&mut self, rel: &str, directory: bool) -> Option<String> {
        let real = self.real(rel)?;
        let found = fs::metadata(self.absolute(&real)).ok()?;
        let kind = if directory {
            found.is_dir()
        } else {
            found.is_file()
        };
        kind.then_some(real)
    }

    /// True when `rel` is a file inside the source tree.
    pub fn is_file(&mut self, rel: &str) -> bool {
        if is_outside(rel) {
            if self.absolute(rel).exists() {
                self.problems.insert(OUTSIDE.to_owned());
            }
            return false;
        }
        self.in_scope(rel, false).is_some()
    }

    /// True when `rel` is a directory inside the source tree.
    pub fn is_dir(&mut self, rel: &str) -> bool {
        self.in_scope(rel, true).is_some()
    }

    /// The listed links that leave the repository, or that form a cycle or a chain over the
    /// limit (case C). Each one becomes a collection gap of the whole run that names the link.
    pub fn refused(&self) -> &BTreeSet<String> {
        &self.refused
    }

    /// The listed links whose target is inside the repository and not in the Git inventory: the
    /// target is missing, or Git ignores it (case B). A collector sees each one as a hidden entry.
    pub fn unlisted(&self) -> &BTreeSet<String> {
        &self.unlisted
    }

    /// Read and digest a file; its input role stays the one it already has.
    ///
    /// A file over `MAX_FILE_BYTES` is not held in memory: it gives `None`, and `size_gap` names it.
    pub fn read(&mut self, rel: &str) -> Option<Vec<u8>> {
        let real = self.real(rel);
        let captured = real
            .as_ref()
            .and_then(|real| self.captured.get(real).cloned());
        let raw = if let Some(raw) = captured {
            raw
        } else {
            match self.load(rel, MAX_FILE_BYTES) {
                Ok(raw) => raw,
                Err(Miss::Over) => {
                    self.oversized.insert(rel.to_owned());
                    return None;
                }
                Err(Miss::Missing | Miss::Unreadable) => return None,
            }
        };
        if !crate::work::permits(&self.root, rel, &raw) {
            return None;
        }
        let current = digest(&raw);
        let conflict = self
            .inputs
            .get(rel)
            .is_some_and(|recorded| recorded.digest != current)
            || real.as_ref().is_some_and(|real| {
                self.inputs.iter().any(|(path, recorded)| {
                    recorded.digest != current
                        && self.reals.get(path).and_then(Option::as_ref) == Some(real)
                })
            });
        if conflict {
            self.problems.insert(CHANGED.to_owned());
            return None;
        }
        self.inputs
            .entry(rel.to_owned())
            .or_insert_with(|| ReadInput::new(current, false, &raw));
        Some(raw)
    }

    /// The bytes of the file `rel` up to `budget`, for a caller that measures many files and needs
    /// no digest: the read is no input, so no later read compares itself with it.
    pub fn read_bounded(&mut self, rel: &str, budget: u64) -> Option<Vec<u8>> {
        self.load(rel, budget).ok()
    }

    /// The one path that resolves and admits a file through the read scope.
    fn load(&mut self, rel: &str, budget: u64) -> Result<Vec<u8>, Miss> {
        if !self.is_file(rel) {
            return Err(Miss::Missing);
        }
        let real = self.real(rel).ok_or(Miss::Missing)?;
        let found = bounded::read_file(&self.absolute(&real), budget);
        if matches!(found, Err(Miss::Unreadable)) {
            self.problems
                .insert(format!("Unreadable resolver input: {rel}"));
        }
        found
    }

    /// Capture one input so later reads, including aliases, use the same bytes and digest.
    pub fn capture(&mut self, rel: &str) -> Option<Vec<u8>> {
        let real = self.real(rel)?;
        let raw = self.read(rel)?;
        self.captured.insert(real, raw.clone());
        Some(raw)
    }

    /// Whether `rel` can be read, for a caller that needs no content. A file that was read before
    /// is not read and digested again, and a file that was refused for its size is not read again:
    /// n imports of one file of size m would cost n times m.
    pub fn readable(&mut self, rel: &str) -> bool {
        if self.oversized.contains(rel) {
            return false;
        }
        self.inputs.contains_key(rel) || self.read(rel).is_some()
    }

    /// The gap text of a file that `read` refused for its size.
    pub fn size_gap(&self, rel: &str) -> Option<String> {
        self.oversized
            .contains(rel)
            .then(|| format!("Source file over the size limit of {MAX_FILE_BYTES} bytes: {rel}"))
    }

    /// Mark a read file as a selected source file.
    pub fn select(&mut self, rel: &str) {
        if let Some(input) = self.inputs.get_mut(rel) {
            input.selected = true;
        }
    }

    /// Sorted file and directory names; symlinks are followed only inside the source tree.
    ///
    /// A directory or an entry that cannot be read is a problem, never a silent omission. A link to
    /// an unlisted target that can be a directory is a directory without entries (#3133).
    pub fn entries(&mut self, rel: &str) -> (Vec<String>, Vec<String>) {
        let (mut files, mut directories) = (Vec::new(), Vec::new());
        let Some(real) = self.real(rel) else {
            return (files, directories);
        };
        let Ok(listing) = fs::read_dir(self.absolute(&real)) else {
            self.problems
                .insert(format!("Unreadable source directory: {rel}"));
            return (files, directories);
        };
        let mut names = Vec::new();
        for entry in listing {
            let problem = match entry.map(|entry| entry.file_name().into_string()) {
                Ok(Ok(name)) => {
                    names.push(name);
                    continue;
                }
                Ok(Err(raw)) => format!(
                    "Source name is not UTF-8: {}",
                    join(rel, &raw.to_string_lossy())
                ),
                Err(_) => format!("Unreadable source directory: {rel}"),
            };
            self.problems.insert(problem);
        }
        names.sort();
        for name in names {
            let child = join(rel, &name);
            let real = self.real(&child);
            if self.unlisted.contains(&normpath(&child)) && can_be_directory(&name) {
                directories.push(name);
                continue;
            }
            let Some(real) = real else {
                continue;
            };
            match fs::metadata(self.absolute(&real)) {
                Ok(found) if found.is_dir() => directories.push(name),
                Ok(found) if found.is_file() => files.push(name),
                Ok(_) => {}
                Err(_) => {
                    self.problems
                        .insert(format!("Unreadable source entry: {child}"));
                }
            }
        }
        (files, directories)
    }

    /// The entries of a directory that `entries` leaves out because they cannot be read soundly:
    /// a symlink whose target does not exist, a name that is not UTF-8, and an entry that is
    /// neither a file nor a directory. Sorted by name.
    pub fn hidden_entries(&mut self, rel: &str) -> Vec<Hidden> {
        let Some(real) = self.real(rel) else {
            return Vec::new();
        };
        let Ok(listing) = fs::read_dir(self.absolute(&real)) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for entry in listing.flatten() {
            let name = entry.file_name();
            if !self.scope.names(&join(rel, &name.to_string_lossy())) {
                continue;
            }
            let item = match self.scope {
                ReadScope::Whole => hidden(&entry),
                ReadScope::Inventory(_) => self.unlisted_entry(rel, &entry),
            };
            let item = item.or_else(|| self.special(rel, &entry));
            found.extend(item);
        }
        found.sort();
        found
    }

    /// The listed entry as a hidden entry: a link whose target the inventory does not list, or
    /// a name that is not UTF-8.
    fn unlisted_entry(&mut self, rel: &str, entry: &fs::DirEntry) -> Option<Hidden> {
        let Ok(name) = entry.file_name().into_string() else {
            return hidden(entry);
        };
        let child = join(rel, &name);
        self.real(&child);
        self.unlisted
            .contains(&normpath(&child))
            .then_some(Hidden::Dangling(name))
    }

    /// The entry as `Hidden::Special` when it resolves inside the source tree to an entry that is
    /// neither a file nor a directory.
    fn special(&mut self, rel: &str, entry: &fs::DirEntry) -> Option<Hidden> {
        let name = entry.file_name().into_string().ok()?;
        let real = self.real(&join(rel, &name))?;
        let kind = fs::metadata(self.absolute(&real)).ok()?;
        (!kind.is_file() && !kind.is_dir()).then_some(Hidden::Special(name))
    }

    /// Build a record from each input's path, digest and selection flag, in path order.
    pub fn inputs<T>(&self, mut record: impl FnMut(&str, &str, bool) -> T) -> Vec<T> {
        self.inputs
            .iter()
            .map(|(path, input)| record(path, &input.digest, input.selected))
            .collect()
    }

    /// The digest captured by the last successful read of this path.
    pub fn input_digest(&self, path: &str) -> Option<&str> {
        self.inputs.get(path).map(|input| input.digest.as_str())
    }

    /// Attach physical line counts from the exact bytes that supplied each digest.
    pub fn measure_files(&self, files: &mut [FileFact]) {
        for file in files {
            file.physical_lines = self
                .inputs
                .get(&file.rel_path)
                .and_then(|input| input.lines);
        }
    }
}

pub(super) fn digest(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

/// The entry as a dangling link or a name that is not UTF-8, or `None`.
fn hidden(entry: &fs::DirEntry) -> Option<Hidden> {
    let path = entry.path();
    let resolved = fs::metadata(&path);
    match entry.file_name().into_string() {
        Err(raw) => Some(Hidden::NotUtf8 {
            name: raw.to_string_lossy().into_owned(),
            directory: resolved.is_ok_and(|found| found.is_dir()),
        }),
        Ok(name) => {
            let link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
            (link && resolved.is_err()).then_some(Hidden::Dangling(name))
        }
    }
}

fn relative_text(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

// A child module that uses this one, never the reverse: `lib.rs` exports its `Entry`.
#[path = "listing.rs"]
pub(crate) mod listing;

#[cfg(test)]
#[path = "../tests/unit/source_tree_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "../tests/unit/read_scope_tests.rs"]
mod read_scope_tests;
