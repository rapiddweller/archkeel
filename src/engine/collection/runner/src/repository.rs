// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reads of the scan identity in the repository (AD-406): the configuration, the contract and
//! the inside contracts, the Git head, and the survey that bounds the work of the collector.
//!
//! A path resolves inside the repository root or is refused: `..`, an absolute path and a symlink
//! out of the root give no bytes. The root comes from the caller; nothing here reads an
//! environment variable, `PATH` or a directory beside the binary.

use crate::git::GitListing;
use crate::identity::Identity;
use crate::refusal::{refused, Refusal};
#[cfg(test)]
use crate::repository_root::{disk_text, local_path};
pub use crate::repository_root::{DirectoryReadError, Over};
pub(crate) use crate::repository_root::{Root, MAX_ENTRIES};
use archkeel_facts::envelope::Dirty;
use archkeel_facts::request::SourceInput;
use archkeel_source::paths::{is_cache_tag, CACHE_SIGNATURE, CACHE_TAG};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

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

/// Controlled directory reads for one operation, with cumulative entry and byte limits.
pub struct ContractDirectories {
    #[cfg(unix)]
    unix: crate::repository_directory_unix::UnixDirectories,
    #[cfg(not(unix))]
    fallback: crate::repository_directory::FallbackDirectories,
    // The one Git listing of the run (#3013), or cached `GitHeadUnavailable` on non-Git roots.
    listing: OnceLock<Result<GitListing, Refusal>>,
}

impl ContractDirectories {
    fn new(
        root: Root,
        bytes: u64,
        listing: Option<GitListing>,
    ) -> Result<Self, DirectoryReadError> {
        let listing = listing.map_or_else(OnceLock::new, |listed| OnceLock::from(Ok(listed)));
        #[cfg(unix)]
        return Ok(Self {
            unix: crate::repository_directory_unix::UnixDirectories::new(root, bytes)?,
            listing,
        });
        #[cfg(not(unix))]
        return Ok(Self {
            fallback: crate::repository_directory::FallbackDirectories::new(root, bytes)?,
            listing,
        });
    }

    /// The one Git listing of the run. Caches `Ok` and `GitHeadUnavailable` across calls.
    pub fn listing(&self) -> Result<&GitListing, Refusal> {
        if let Some(cached) = self.listing.get() {
            return cached.as_ref().map_err(Clone::clone);
        }
        match crate::git::listing(self.root().path()) {
            Err(err) if err.kind != crate::refusal::RefusalKind::GitHeadUnavailable => Err(err),
            other => self
                .listing
                .get_or_init(|| other)
                .as_ref()
                .map_err(Clone::clone),
        }
    }

    /// The physical name of the repository root, when it has a directory name.
    pub fn root_name(&self) -> Option<&str> {
        self.root().path().file_name()?.to_str()
    }

    /// The resolved canonical repository root owned by this directory handle.
    pub(crate) fn root(&self) -> &Root {
        #[cfg(unix)]
        return self.unix.root();
        #[cfg(not(unix))]
        return self.fallback.root();
    }

    /// The observed Git head and dirty state. They do not authorize any file.
    pub fn git_state(&self) -> (Option<String>, Option<bool>) {
        let path = self.root().path();
        if crate::git::root(path).is_err() {
            return (None, None);
        }
        (crate::git::head(path).ok(), crate::git::dirty(path).ok())
    }

    /// Read a regular file. Only a missing file gives `None`.
    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>, DirectoryReadError> {
        #[cfg(unix)]
        return self.unix.read(path);
        #[cfg(not(unix))]
        return self.fallback.read(path);
    }

    /// Hold the one advisory lock of the contract root while `work` runs.
    pub fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        #[cfg(unix)]
        return self.unix.exclusive(work);
        #[cfg(not(unix))]
        return self.fallback.exclusive(work);
    }

    /// Run a read of the contract under the advisory lock on Unix, or unguarded without it.
    pub fn guarded<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        #[cfg(unix)]
        return self.unix.guarded(work);
        #[cfg(not(unix))]
        return self.fallback.guarded(work);
    }

    /// Replace or create a regular file below the root without following links.
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), DirectoryReadError> {
        let blocked = match self.listing() {
            Ok(listing) => {
                !listing.paths().contains(path) && crate::git::ignored(self.root().path(), path)
            }
            Err(err) => err.kind != crate::refusal::RefusalKind::GitHeadUnavailable,
        };
        if blocked {
            return Err(DirectoryReadError::Unreadable);
        }
        #[cfg(unix)]
        return self.unix.write(path, bytes);
        #[cfg(not(unix))]
        return self.fallback.write(path, bytes);
    }

    /// List immediate real directories as repository-relative paths. `""` names the root.
    pub fn child_dirs(&self, path: &str) -> Result<Vec<String>, DirectoryReadError> {
        #[cfg(unix)]
        let children = self.unix.child_dirs(path)?;
        #[cfg(not(unix))]
        let children = self.fallback.child_dirs(path)?;
        // Skip directories without tracked/unignored `.archkeel.json` or submodule gitlinks (#2442).
        // Non-Git roots and warnings keep the directory walk so unreadable ignore rules fail closed.
        let listing = match self.listing() {
            Ok(listing) if listing.warning().is_none() => listing,
            Ok(_) => return Ok(children),
            Err(err) if err.kind == crate::refusal::RefusalKind::GitHeadUnavailable => {
                return Ok(children);
            }
            Err(_) => return Err(DirectoryReadError::Unreadable),
        };
        Ok(children
            .into_iter()
            .filter(|dir| listing.keeps_contract_dir(dir))
            .collect())
    }
}

/// The largest configuration file that the core reads.
pub(crate) const MAX_CONFIG_BYTES: u64 = 1 << 20;
/// The most directory entries below the proven cache directories of the root (AD-432).
const MAX_CACHE_ENTRIES: usize = 1_000_000;
/// The deepest directory below the root that the survey enters.
const MAX_DEPTH: usize = 256;
/// The most bytes of all regular files below the root.
const MAX_TOTAL_BYTES: u64 = 1 << 30;

#[derive(Debug)]
struct ContractState {
    root: Root,
    source_input: Option<SourceInput>,
    listing: GitListing,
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
pub(crate) fn verify_source_input(
    root: &Root,
    identity: &Identity<'_>,
) -> Result<SourceInput, Refusal> {
    let root_text = root
        .path()
        .to_str()
        .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
    let head = crate::git::head(root.path())?;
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
    Ok(SourceInput {
        root: root_text.to_owned(),
        git_head: head,
        dirty: Dirty::Known(dirty),
    })
}

impl ContractFiles {
    /// Open the repository boundary for a directory walk without reading a root contract first.
    /// `listing` is the Git listing that the run already holds; without one, the handle lists once.
    pub fn directory(
        identity: &Identity<'_>,
        budget: u64,
        listing: Option<GitListing>,
    ) -> Result<ContractDirectories, Refusal> {
        let root = root_of(identity)?;
        ContractDirectories::new(root, budget, listing)
            .map_err(|_| Refusal::contract("the repository directory cannot be opened"))
    }

    /// Prepare repository-level state (`git::head`, `repository::survey`, `git::dirty`) once on an
    /// already-opened `ContractDirectories` handle so every part of a run shares one verified
    /// `(Root, SourceInput)` and one root contract byte buffer.
    pub fn prepare_repository(
        directories: &ContractDirectories,
        identity: &Identity<'_>,
        root_contract: (String, Vec<u8>),
    ) -> Result<Self, Refusal> {
        let root = directories.root().clone();
        let source_input = verify_source_input(&root, identity)?;
        let listing = directories.listing()?.clone();
        Ok(Self::from_verified(
            root,
            root_contract,
            Some(source_input),
            listing,
        ))
    }

    /// Bind an already-verified inventory's Git state onto open directories without repeating
    /// `survey`, `git::head`, or `git::dirty`.
    pub fn from_inventory(
        directories: &ContractDirectories,
        canonical_root: &str,
        git_head: &str,
        dirty: bool,
        root_contract: (String, Vec<u8>),
    ) -> Result<Self, Refusal> {
        let root = directories.root().clone();
        let root_text = root
            .path()
            .to_str()
            .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
        if root_text != canonical_root {
            return Err(refused(
                "root",
                "inventory root differs from open directory root",
            ));
        }
        let source_input = SourceInput {
            root: root_text.to_owned(),
            git_head: git_head.to_owned(),
            dirty: Dirty::Known(dirty),
        };
        let listing = directories.listing()?.clone();
        Ok(Self::from_verified(
            root,
            root_contract,
            Some(source_input),
            listing,
        ))
    }

    pub(crate) fn from_verified(
        root: Root,
        file: (String, Vec<u8>),
        source_input: Option<SourceInput>,
        listing: GitListing,
    ) -> Self {
        Self {
            state: Arc::new(ContractState {
                root,
                source_input,
                listing,
            }),
            file,
        }
    }

    pub(crate) fn root(&self) -> &Root {
        &self.state.root
    }

    pub(crate) fn source_input(&self) -> Option<&SourceInput> {
        self.state.source_input.as_ref()
    }

    /// The one Git listing of the run that opened this contract.
    pub(crate) fn listing(&self) -> &GitListing {
        &self.state.listing
    }

    pub(crate) fn read(
        root: Root,
        path: String,
        budget: u64,
        listing: GitListing,
    ) -> Result<Self, Refusal> {
        let bytes = match root.read(&path, budget) {
            Ok(Some((_, bytes))) => bytes,
            Ok(None) => {
                return Err(Refusal::contract(format!(
                    "the core cannot read the contract {path}; {}",
                    crate::migration::MIGRATION_HINT
                )))
            }
            Err(Over(path)) => {
                return Err(Refusal::contract(format!(
                    "{path} holds more than {budget} bytes"
                )))
            }
        };
        Ok(Self::from_verified(root, (path, bytes), None, listing))
    }

    /// The directory reader of the repository that holds this contract, for a directory contract.
    pub fn directories(&self, budget: u64) -> Result<ContractDirectories, Refusal> {
        ContractDirectories::new(
            self.state.root.clone(),
            budget,
            Some(self.state.listing.clone()),
        )
        .map_err(|_| Refusal::contract("the repository directory cannot be opened"))
    }

    /// Read a mount through the same bounded repository reader as the root contract.
    pub fn read_inside(&self, path: &str, budget: u64) -> Result<Option<(String, Vec<u8>)>, Over> {
        self.state.root.read(path, budget)
    }
}

/// Whether a tag proves `directory` as a cache: a regular file, not a link, with the signature.
pub(crate) fn is_cache(directory: &Path) -> bool {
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
/// source tree charges each byte that a collector reads there (AD-420). The survey selects no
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
#[path = "../tests/unit/repository_tests.rs"]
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
