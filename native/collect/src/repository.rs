// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reads of the scan identity in the repository (AD-406): the configuration, the contract and
//! the inside contracts, the Git head, and the survey that bounds the work of the collector.
//!
//! A path resolves inside the repository root or is refused: `..`, an absolute path and a symlink
//! out of the root give no bytes. The root comes from the caller; nothing here reads an
//! environment variable, `PATH` or a directory beside the binary.

use crate::identity::Identity;
use crate::refusal::{refused, Refusal};
use archkeel_facts::envelope::Dirty;
use archkeel_facts::request::Snapshot;
use archkeel_snapshot::paths::{is_cache_tag, CACHE_SIGNATURE, CACHE_TAG};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

#[cfg(feature = "test-prep-count")]
use std::sync::atomic::AtomicUsize;

#[cfg(feature = "test-prep-count")]
static SURVEY_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "test-prep-count")]
static ROOT_RESOLUTION_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Number of `repository::survey` calls recorded under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn survey_count() -> usize {
    crate::prep_counter::get(&SURVEY_COUNT)
}

/// Number of `repository::root_of` calls recorded under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn root_resolution_count() -> usize {
    crate::prep_counter::get(&ROOT_RESOLUTION_COUNT)
}

#[cfg(unix)]
#[path = "repository_directory_unix.rs"]
mod directory;
#[cfg(not(unix))]
#[path = "repository_directory.rs"]
mod directory;
pub use directory::{ContractDirectories, DirectoryReadError};

/// The largest configuration file that the core reads.
pub(crate) const MAX_CONFIG_BYTES: u64 = 1 << 20;
/// The work budget of the survey: the most directory entries below the root (AD-406, #1099).
const MAX_ENTRIES: usize = 100_000;
/// The most directory entries below the proven cache directories of the root (AD-432).
const MAX_CACHE_ENTRIES: usize = 1_000_000;
/// The deepest directory below the root that the survey enters.
const MAX_DEPTH: usize = 256;
/// The most bytes of all regular files below the root.
const MAX_TOTAL_BYTES: u64 = 1 << 30;

/// The repository root: a canonical absolute directory.
#[derive(Clone, Debug)]
pub(crate) struct Root(PathBuf);

#[derive(Debug)]
struct ContractState {
    root: Root,
    snapshot: Option<Snapshot>,
}

/// Root contract bytes and the repository boundary for its mounts.
#[derive(Debug)]
pub struct ContractFiles {
    state: Arc<ContractState>,
    /// The repository path and bytes of the root contract.
    pub file: (String, Vec<u8>),
}

/// The repository root of `identity`: the supplied root, or its work tree when the shell supplied
/// no explicit root.
pub(crate) fn root_of(identity: &Identity<'_>) -> Result<Root, Refusal> {
    #[cfg(feature = "test-prep-count")]
    crate::prep_counter::bump(&ROOT_RESOLUTION_COUNT);
    let supplied = Root::of(identity.root).map_err(|why| refused("root", why))?;
    if !identity.discover_root {
        return Ok(supplied);
    }
    let repository = crate::git::root(supplied.path()).map_err(|why| refused("root", why))?;
    let text = repository
        .to_str()
        .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
    Root::of(text).map_err(|why| refused("root", why))
}

/// Verify Git `HEAD`, work-budget survey, and dirty state for `root` against `identity`.
pub(crate) fn verify_snapshot(root: &Root, identity: &Identity<'_>) -> Result<Snapshot, Refusal> {
    let root_text = root
        .path()
        .to_str()
        .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
    let head = crate::git::head(root.path()).map_err(|why| refused("git head", why))?;
    if let Some(claimed) = identity.git_head {
        if head != claimed {
            return Err(refused(
                "git head",
                format!("the shell names the commit {claimed}, and HEAD is {head}"),
            ));
        }
    }
    survey(root).map_err(|why| refused("work budget", why))?;
    let dirty = crate::git::dirty(root.path()).map_err(|why| refused("dirty", why))?;
    if identity.dirty.is_some_and(|claimed| claimed != dirty) {
        return Err(refused("dirty", "the request differs from the repository"));
    }
    Ok(Snapshot {
        root: root_text.to_owned(),
        git_head: head,
        dirty: Dirty::Known(dirty),
    })
}

impl ContractFiles {
    /// Open the repository boundary for a directory walk without reading a root contract first.
    pub fn directory(identity: &Identity<'_>, budget: u64) -> Result<ContractDirectories, Refusal> {
        let root = root_of(identity)?;
        ContractDirectories::new(root, budget)
            .map_err(|_| Refusal::contract("the repository directory cannot be opened"))
    }

    pub(crate) fn from_verified(
        root: Root,
        file: (String, Vec<u8>),
        snapshot: Option<Snapshot>,
    ) -> Self {
        Self {
            state: Arc::new(ContractState { root, snapshot }),
            file,
        }
    }

    pub(crate) fn root(&self) -> &Root {
        &self.state.root
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        self.state.snapshot.as_ref()
    }

    pub(crate) fn read(root: Root, path: String, budget: u64) -> Result<Self, Refusal> {
        let bytes = match root.read(&path, budget) {
            Ok(Some((_, bytes))) => bytes,
            Ok(None) => {
                return Err(Refusal::contract(format!(
                    "the core cannot read the contract {path}"
                )))
            }
            Err(Over(path)) => {
                return Err(Refusal::contract(format!(
                    "{path} holds more than {budget} bytes"
                )))
            }
        };
        Ok(Self::from_verified(root, (path, bytes), None))
    }

    /// The directory reader of the repository that holds this contract, for a directory contract.
    pub fn directories(&self, budget: u64) -> Result<ContractDirectories, Refusal> {
        ContractDirectories::new(self.state.root.clone(), budget)
            .map_err(|_| Refusal::contract("the repository directory cannot be opened"))
    }

    /// Read a mount through the same bounded repository reader as the root contract.
    pub fn read_inside(&self, path: &str, budget: u64) -> Result<Option<(String, Vec<u8>)>, Over> {
        self.state.root.read(path, budget)
    }
}

/// Only disk paths with ordinary Win32 names can lose their verbatim prefix (AD-442).
#[cfg(any(windows, test))]
fn disk_text(text: &str) -> Option<&str> {
    let plain = text.strip_prefix(r"\\?\").unwrap_or(text);
    let bytes = plain.as_bytes();
    if !matches!(bytes, [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic()) {
        return None;
    }
    let rest = plain.get(3..)?;
    (rest.is_empty() || rest.split('\\').all(ordinary_name)).then_some(plain)
}

#[cfg(any(windows, test))]
fn ordinary_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|ch| ch < ' ' || r#"/:<>"|?*"#.contains(ch))
        && !device
}

/// Keep one form for the request, the reported root and the contained reads.
fn local_path(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        match path.components().next()? {
            Component::Prefix(prefix)
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) =>
            {
                disk_text(path.to_str()?).map(PathBuf::from)
            }
            _ => None,
        }
    }
    #[cfg(not(windows))]
    Some(path.to_path_buf())
}

impl Root {
    /// The root of `text`. It must be absolute and canonical, as the shell resolves it, so the
    /// root of the request and the snapshot root of the collector are one path.
    pub(crate) fn of(text: &str) -> Result<Root, String> {
        let path = Path::new(text);
        if !path.is_absolute() {
            return Err(format!("the root {text} is not an absolute path"));
        }
        let path = local_path(path).ok_or_else(|| {
            format!("the root {text} is not canonical or not a supported local disk path")
        })?;
        let canonical = fs::canonicalize(&path)
            .map_err(|error| format!("the root {text} cannot be resolved: {error}"))?;
        let canonical = local_path(&canonical)
            .ok_or_else(|| format!("the root {text} resolves to an unsupported path"))?;
        // The text, not the `Path`: `Path` equality skips a `.` part.
        if canonical.as_os_str() != path.as_os_str() {
            return Err(format!(
                "the root {text} is not canonical; it resolves to {}",
                canonical.display()
            ));
        }
        if !canonical.is_dir() {
            return Err(format!("the root {text} is not a directory"));
        }
        Ok(Root(canonical))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// The real path of `relative` when it resolves inside the root, else `None`.
    fn contained(&self, relative: &str) -> Option<PathBuf> {
        let target = local_path(&fs::canonicalize(self.0.join(relative)).ok()?)?;
        target.starts_with(&self.0).then_some(target)
    }

    pub(crate) fn absent(&self, relative: &str) -> bool {
        let (parent, name) = relative.rsplit_once('/').unwrap_or((".", relative));
        if name.is_empty() || matches!(name, "." | "..") {
            return false;
        }
        self.contained(parent).is_some_and(|folder| {
            folder.is_dir()
                && fs::symlink_metadata(folder.join(name))
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        })
    }

    /// The repository-relative POSIX path of a contained real path.
    pub(crate) fn identity(&self, target: &Path) -> Option<String> {
        let rest = target.strip_prefix(&self.0).ok()?;
        let parts: Option<Vec<&str>> = rest
            .components()
            .map(|part| match part {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        Some(parts?.join("/"))
    }

    /// `read_inside` of the shell: the identity and the bytes of a contained file, `None` when
    /// the path is missing, not a file or outside the root, and an error over `budget` bytes.
    pub(crate) fn read(
        &self,
        relative: &str,
        budget: u64,
    ) -> Result<Option<(String, Vec<u8>)>, Over> {
        let Some(target) = self.contained(relative) else {
            return Ok(None);
        };
        let Some(identity) = self.identity(&target) else {
            return Ok(None);
        };
        if !target.is_file() {
            return Ok(None);
        }
        let Ok(file) = fs::File::open(&target) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        if file
            .take(budget.saturating_add(1))
            .read_to_end(&mut bytes)
            .is_err()
        {
            return Ok(None);
        }
        if bytes.len() as u64 > budget {
            return Err(Over(relative.to_owned()));
        }
        Ok(Some((identity, bytes)))
    }

    /// `load_config`: the path is a contained directory, or a file when `file_too`.
    /// The names of a directory as a listing input records them (AD-538): the sorted names of its
    /// files and directories (a link counts as what it resolves to), one for each line. `None`
    /// when the directory cannot be read.
    pub(crate) fn names_of(&self, relative: &str) -> Option<String> {
        let path = self.contained(relative.trim_end_matches('/'))?;
        let mut names = Vec::new();
        for entry in std::fs::read_dir(path).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let kind = std::fs::metadata(entry.path()).ok()?;
            if kind.is_file() || kind.is_dir() {
                names.push(name);
            }
        }
        names.sort();
        Some(names.join("\n"))
    }

    pub(crate) fn is_dir_or_file(&self, relative: &str, file_too: bool) -> bool {
        self.contained(relative)
            .is_some_and(|target| target.is_dir() || (file_too && target.is_file()))
    }

    /// `load_config`: the path is a contained file.
    pub(crate) fn is_file(&self, relative: &str) -> bool {
        self.contained(relative)
            .is_some_and(|target| target.is_file())
    }
}

/// A file over the byte budget of its read.
#[derive(Debug, PartialEq, Eq)]
pub struct Over(pub String);

/// Whether a tag proves `directory` as a cache: a regular file, not a link, with the signature.
fn is_cache(directory: &Path) -> bool {
    let tag = directory.join(CACHE_TAG);
    let mut start = [0u8; CACHE_SIGNATURE.len()];
    fs::symlink_metadata(&tag).is_ok_and(|data| data.is_file())
        && fs::File::open(&tag)
            .and_then(|mut file| file.read_exact(&mut start))
            .is_ok()
        && is_cache_tag(&start)
}

/// The work budget of a collection: each directory entry below the root is charged one unit,
/// without following a symlink and without `.git`. A root over the count, the depth or the byte
/// total is refused by name, so the collector never starts on it.
///
/// The files below a proven cache directory are build output (AD-432). Their depth is charged, and
/// their entries are charged to a budget of their own, because a collector can list them and a
/// used build directory holds more entries than the source. Their bytes are not charged: the
/// snapshot charges each byte that a collector reads there (AD-420). The survey selects no
/// source, so this rule cannot remove a file from a scan.
pub(crate) fn survey(root: &Root) -> Result<(), String> {
    #[cfg(feature = "test-prep-count")]
    crate::prep_counter::bump(&SURVEY_COUNT);
    survey_within(root, MAX_CACHE_ENTRIES)
}

/// The survey with a stated budget for the entries below the proven cache directories.
fn survey_within(root: &Root, cache_entries: usize) -> Result<(), String> {
    let mut stack: Vec<(PathBuf, usize, bool)> = vec![(root.path().to_path_buf(), 0, false)];
    let (mut entries, mut cached, mut bytes) = (0usize, 0usize, 0u64);
    while let Some((directory, depth, inherited)) = stack.pop() {
        if depth > MAX_DEPTH {
            return Err(format!(
                "the repository has a directory deeper than {MAX_DEPTH} levels"
            ));
        }
        let cache = inherited || is_cache(&directory);
        let listing = match fs::read_dir(&directory) {
            Ok(listing) => listing,
            // Build output is not source: a parallel build removes its temporary directories, so
            // a directory below a proven cache can vanish. Its entries are not charged.
            Err(_) if cache => continue,
            Err(error) => {
                return Err(format!("cannot list {}: {error}", directory.display()));
            }
        };
        for entry in listing {
            if cache {
                cached = cached.saturating_add(1);
            } else {
                entries = entries.saturating_add(1);
            }
            if entries > MAX_ENTRIES {
                return Err(format!(
                    "the repository has more than {MAX_ENTRIES} entries, the work budget of \
                     the collector in the core process"
                ));
            }
            if cached > cache_entries {
                return Err(format!(
                    "the repository has more than {cache_entries} entries below its cache \
                     directories, the work budget of the collector in the core process"
                ));
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) if cache => continue,
                Err(error) => {
                    return Err(format!("cannot list {}: {error}", directory.display()));
                }
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && entry.file_name() != ".git" {
                stack.push((entry.path(), depth.saturating_add(1), cache));
            } else if kind.is_file() && !cache {
                bytes = charged(bytes, entry.metadata().map_or(0, |data| data.len()))?;
            }
        }
    }
    Ok(())
}

/// The byte total after one more file, or the refusal over `MAX_TOTAL_BYTES`.
fn charged(total: u64, size: u64) -> Result<u64, String> {
    let total = total.saturating_add(size);
    if total > MAX_TOTAL_BYTES {
        return Err(format!(
            "the repository holds more than {MAX_TOTAL_BYTES} bytes of files; a build \
             directory counts as source unless it holds a CACHEDIR.TAG file"
        ));
    }
    Ok(total)
}

#[cfg(test)]
#[path = "repository_tests.rs"]
pub(crate) mod tests;

/// A configuration path must be a safe POSIX relative path.
pub(crate) fn safe_config(path: &str) -> Result<(), Refusal> {
    let safe = !path.is_empty()
        && path != "."
        && !path.starts_with('/')
        && !path.split('/').any(|part| part == "..")
        && !path.contains(['\0', '\\', ':', '*', '?', '[', ']', '{', '}', '!']);
    if safe {
        Ok(())
    } else {
        Err(refused(
            "config",
            "--config must be a safe POSIX relative path",
        ))
    }
}
