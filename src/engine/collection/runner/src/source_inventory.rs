// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Canonical repository file inventory, compiler identity digest, and definition body digests.

#[path = "source_inventory_hash.rs"]
mod hash;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::iter::successors;
use std::path::Path;

use archkeel_facts::identity::sha256_hex;
use archkeel_source::paths::join;

use crate::identity::Identity;
use crate::refusal::{refused, Refusal};
use crate::repository;

use crate::git::{self, GitListing};

/// The paths that the evidence key binds: `tracked` and each declared extra input.
/// A collector reads only these paths (#3013).
pub(crate) fn key_inputs(tracked: &BTreeSet<String>, inputs: &[ExtraInput]) -> BTreeSet<String> {
    let extra = inputs.iter().flat_map(|input| input.of(tracked.iter()));
    tracked.iter().cloned().chain(extra).collect()
}

/// Canonical repository file inventory, live Git state, and source digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceInventory {
    /// Canonical absolute repository root.
    pub canonical_root: String,
    /// Live Git `HEAD` commit hash.
    pub git_head: String,
    /// Live Git working-tree dirty state.
    pub dirty: bool,
    /// SHA-256 over sorted `(path, state_or_digest)` and a marker if Git warned.
    /// The digest excludes `.archkeel.json` nodes.
    pub digest: String,
    /// Number of source entries hashed in `digest`.
    pub file_count: usize,
    /// Sorted `(path, state_or_digest)` for non-contract files in the inventory.
    pub entries: BTreeMap<String, String>,
    /// Producer-requested paths absent from the source listing, outside the Base digest.
    pub(crate) supplemental: BTreeMap<String, String>,
    /// The Git listing that `entries` digests.
    pub listing: GitListing,
}

impl SourceInventory {
    /// Keep installed inputs out of project discovery. Bind the exact read set in Base.
    pub(crate) fn bind_installed(
        &mut self,
        directory: &'static str,
        extras: &mut BTreeMap<String, Option<String>>,
    ) -> Result<(), Refusal> {
        let root =
            repository::Root::of(&self.canonical_root).map_err(|why| refused("root", why))?;
        let paths = self.listing.installed(root.path(), directory)?;
        let hashes = hash::hash_all_paths(&root, &paths)?;
        extras.extend(hashes.into_iter().map(|(p, h)| (p, Some(h))));
        let scope = self.listing.extended(paths);
        self.listing.installed.insert(directory, scope);
        Ok(())
    }

    /// The state or digest of a listed file or of an extra producer input.
    pub(crate) fn state_of(&self, path: &str) -> Option<&String> {
        self.entries
            .get(path)
            .or_else(|| self.supplemental.get(path))
    }
}

/// The files that a producer reads in known directories, also when Git ignores them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ExtraInput {
    /// The producer reads them beside each listed file of this name, for example a manifest.
    pub(crate) next_to: &'static str,
    /// It also reads them in each directory at or above a listed file with this extension.
    pub(crate) above: Option<&'static str>,
    /// The paths of the extra inputs relative to such a directory.
    pub(crate) paths: &'static [&'static str],
}

impl ExtraInput {
    /// Whether `listed` is a `next_to` file.
    pub(crate) fn is_next_to(&self, listed: &str) -> bool {
        archkeel_source::paths::basename(listed) == self.next_to
    }

    /// The paths of these inputs for all `listed` files.
    pub(crate) fn of<'a>(&self, listed: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
        let mut dirs = BTreeSet::new();
        for path in listed {
            let (dir, name) = (
                archkeel_source::paths::dirname(path),
                archkeel_source::paths::basename(path),
            );
            if self.is_next_to(path) {
                dirs.insert(dir);
            }
            if self.above.is_some() && Path::new(name).extension() == self.above.map(OsStr::new) {
                let parent =
                    |dir: &&'a str| (!dir.is_empty()).then(|| archkeel_source::paths::dirname(dir));
                dirs.extend(successors(Some(dir), parent));
            }
        }
        dirs.iter()
            .flat_map(|dir| self.paths.iter().map(|path| join(dir, path)))
            .collect()
    }
}

/// One single-location definition span for body digest calculation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefinitionBodySpan {
    /// Definition identifier.
    pub id: String,
    /// Repository-relative POSIX path.
    pub path: String,
    /// One-based inclusive start line.
    pub start_line: usize,
    /// One-based inclusive end line.
    pub end_line: usize,
}

/// Collect the canonical repository file inventory and live Git state in one pass.
/// The inventory hashes each declared extra input in the same read, also when Git ignores it.
/// An absent extra input has the state `missing`, so its creation changes the digests.
pub(crate) fn snapshot_digests(
    identity: &Identity<'_>,
    listing: &GitListing,
    extra_paths: &[String],
    extra_inputs: &[ExtraInput],
) -> Result<SourceInventory, Refusal> {
    let root = repository::root_of(identity)?;
    let root_text = root
        .path()
        .to_str()
        .ok_or_else(|| refused("root", "the root is not UTF-8"))?
        .to_owned();
    let git_head = git::head(root.path())?;
    // In a fresh checkout Git can re-read every file. Only the dirty flag needs that result.
    std::thread::scope(|scope| {
        let status = std::thread::Builder::new()
            .spawn_scoped(scope, || git::dirty(root.path()))
            .map_err(|why| refused("dirty", format!("cannot start Git status check: {why}")))?;
        let tracked = with_extra_paths(listing.paths(), identity.config, extra_paths)?;
        let extra: Vec<_> = key_inputs(&tracked, extra_inputs)
            .difference(&tracked)
            .cloned()
            .collect();
        let linked = hash::below_links(&root, &extra);
        let all_paths: Vec<_> = tracked
            .iter()
            .chain(extra.iter().filter(|path| !linked.contains_key(*path)))
            .cloned()
            .collect();
        let mut hashed = hash::hash_all_paths(&root, &all_paths)?;
        hashed.extend(linked);
        let mut entries = BTreeMap::new();
        for path in tracked {
            let Some(digest) = hashed.remove(&path) else {
                continue;
            };
            if !is_contract_node(&path) {
                entries.insert(path, digest);
            }
        }
        let file_count = entries.len();
        // The Git launcher can write a temporary path that changes on every run.
        let serialized = if listing.warning().is_some() {
            serde_json::to_vec(&(&entries, "git-listing-warning"))
        } else {
            serde_json::to_vec(&entries)
        }
        .map_err(|why| refused("collector", format!("cannot encode inventory: {why}")))?;
        let digest = sha256_hex(&serialized);
        let dirty = status
            .join()
            .map_err(|_| refused("dirty", "git status check panicked"))?
            .map_err(|why| refused("dirty", why))?;
        Ok(SourceInventory {
            canonical_root: root_text,
            git_head,
            dirty,
            digest,
            file_count,
            entries,
            supplemental: hashed.into_iter().collect(),
            listing: listing.clone(),
        })
    })
}

/// Compute SHA-256 body digests for single-location definitions within `root`.
///
/// Groups spans by file so each file is read at most once through the contained `Root` boundary.
pub fn definition_body_digests(
    root_path: &str,
    discover_root: bool,
    spans: &[DefinitionBodySpan],
    max_file_bytes: u64,
) -> Result<BTreeMap<String, String>, Refusal> {
    let identity = Identity {
        root: root_path,
        config: "archkeel.toml",
        discover_root,
        git_head: None,
        dirty: None,
    };
    let root = repository::root_of(&identity)?;
    let mut grouped: BTreeMap<&str, Vec<&DefinitionBodySpan>> = BTreeMap::new();
    for span in spans {
        grouped.entry(span.path.as_str()).or_default().push(span);
    }
    let mut digests = BTreeMap::new();
    for (path, file_spans) in grouped {
        let bytes = match root.read(path, max_file_bytes) {
            Ok(Some((_, bytes))) => bytes,
            Ok(None) => {
                return Err(refused(
                    "collector",
                    format!("cannot read measured source {path}"),
                ));
            }
            Err(over) => {
                return Err(refused(
                    "collector",
                    format!("{} exceeds the {max_file_bytes}-byte limit", over.0),
                ));
            }
        };
        // A body is one contiguous byte slice, including any CR in CRLF input.
        let starts: Vec<_> = std::iter::once(0)
            .chain(
                bytes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, b)| (*b == b'\n').then_some(i + 1)),
            )
            .collect();
        // Generated sources can put many definitions on the same line. Span order does not group them.
        let mut ranges = BTreeMap::new();
        for span in file_spans {
            let digest = match ranges.entry((span.start_line, span.end_line)) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(range) => range.insert(body_digest(&bytes, &starts, span)?),
            };
            digests.insert(span.id.clone(), digest.clone());
        }
    }
    Ok(digests)
}

fn body_digest(
    bytes: &[u8],
    starts: &[usize],
    span: &DefinitionBodySpan,
) -> Result<String, Refusal> {
    if span.start_line == 0 || span.start_line > span.end_line || span.end_line > starts.len() {
        return Err(refused(
            "collector",
            format!(
                "definition {} outside measured source {}",
                span.id, span.path
            ),
        ));
    }
    let start = starts[span.start_line - 1];
    let end = starts
        .get(span.end_line)
        .map_or(bytes.len(), |next| next - 1);
    Ok(sha256_hex(&bytes[start..end]))
}

fn is_contract_node(path: &str) -> bool {
    path == ".archkeel.json" || path.ends_with("/.archkeel.json")
}

fn with_extra_paths(
    listed: &BTreeSet<String>,
    config: &str,
    extra_paths: &[String],
) -> Result<BTreeSet<String>, Refusal> {
    let mut paths = listed.clone();
    for extra in std::iter::once(config).chain(extra_paths.iter().map(String::as_str)) {
        if extra.is_empty() {
            continue;
        }
        if !crate::repository_root::relative(extra) {
            return Err(refused(
                "config",
                format!("snapshot input path leaves the project root: {extra}"),
            ));
        }
        paths.insert(extra.to_owned());
    }
    Ok(paths)
}

#[cfg(test)]
#[path = "../tests/unit/source_inventory_tests.rs"]
mod tests;
