// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Canonical repository file inventory, compiler identity digest, and definition body digests.

#[path = "source_inventory_hash.rs"]
mod hash;

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::identity::{inside, sha256_hex};

use crate::identity::Identity;
use crate::refusal::{refused, Refusal};
use crate::repository;

use crate::git;

const STORY_EXCLUDE: &str = ".archkeel/stories/*.story.json";
const DRAFT_PATH: &str = ".archkeel.draft.json";

/// Canonical repository file inventory, live Git state, and source digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceInventory {
    /// Canonical absolute repository root.
    pub canonical_root: String,
    /// Live Git `HEAD` commit hash.
    pub git_head: String,
    /// Live Git working-tree dirty state.
    pub dirty: bool,
    /// SHA-256 over sorted `(path, state_or_digest)` excluding `.archkeel.json` nodes;
    /// the selected producers finalize this digest with their toolchain inputs.
    pub digest: String,
    /// Number of source entries hashed in `digest`.
    pub file_count: usize,
    /// Sorted `(path, state_or_digest)` for non-contract files in the inventory.
    pub entries: BTreeMap<String, String>,
    /// Producer-requested paths absent from the source listing, outside the Base digest.
    pub(crate) supplemental: BTreeMap<String, String>,
}

impl SourceInventory {
    /// The state or digest of a listed file or of an extra producer input.
    pub(crate) fn state_of(&self, path: &str) -> Option<&String> {
        self.entries
            .get(path)
            .or_else(|| self.supplemental.get(path))
    }
}

/// A file that a producer reads beside each listed `next_to` file, also when Git ignores it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ExtraInput {
    /// The file name of the listed file, for example a manifest.
    pub(crate) next_to: &'static str,
    /// The path of the extra input relative to the directory of that file.
    pub(crate) path: &'static str,
}

impl ExtraInput {
    /// The path of this input beside `listed`, or `None` when `listed` is not a `next_to` file.
    pub(crate) fn beside(&self, listed: &str) -> Option<String> {
        if listed == self.next_to {
            return Some(self.path.to_owned());
        }
        let dir = listed.strip_suffix(self.next_to)?.strip_suffix('/')?;
        Some(format!("{dir}/{}", self.path))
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
        let listing = git::files(root.path(), &[], &[STORY_EXCLUDE.to_owned()])
            .map_err(|why| refused("collector", format!("cannot list source files: {why}")))?;
        if !listing.status.success() {
            return Err(refused("collector", "cannot list source files with Git"));
        }
        let tracked = collect_tracked_paths(&listing.stdout, identity.config, extra_paths)?;
        let named: BTreeSet<String> = tracked
            .iter()
            .flat_map(|path| extra_inputs.iter().filter_map(|input| input.beside(path)))
            .collect();
        let extra: Vec<_> = named.difference(&tracked).cloned().collect();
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
        let serialized = serde_json::to_vec(&entries)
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
        for span in file_spans {
            if span.start_line == 0
                || span.start_line > span.end_line
                || span.end_line > starts.len()
            {
                return Err(refused(
                    "collector",
                    format!("definition {} outside measured source {}", span.id, path),
                ));
            }
            let start = starts[span.start_line - 1];
            let end = starts
                .get(span.end_line)
                .map_or(bytes.len(), |next| next - 1);
            digests.insert(span.id.clone(), sha256_hex(&bytes[start..end]));
        }
    }
    Ok(digests)
}

fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && inside(path)
        && !path.contains('\0')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn is_contract_node(path: &str) -> bool {
    path == ".archkeel.json" || path.ends_with("/.archkeel.json")
}

fn collect_tracked_paths(
    stdout: &[u8],
    config: &str,
    extra_paths: &[String],
) -> Result<BTreeSet<String>, Refusal> {
    let mut paths = BTreeSet::new();
    for raw in stdout.split(|&b| b == 0).filter(|raw| !raw.is_empty()) {
        let text = std::str::from_utf8(raw)
            .map_err(|_| refused("collector", "a Git source path is not UTF-8"))?;
        if !is_safe_relative(text) {
            return Err(refused(
                "collector",
                format!("snapshot path leaves the project root: {text}"),
            ));
        }
        if text != DRAFT_PATH {
            paths.insert(text.to_owned());
        }
    }
    for extra in std::iter::once(config).chain(extra_paths.iter().map(String::as_str)) {
        if extra.is_empty() {
            continue;
        }
        if !is_safe_relative(extra) {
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
