// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Canonical repository file inventory, compiler identity digest, and definition body digests.

#[path = "source_inventory_hash.rs"]
mod hash;

use std::collections::btree_map::Entry;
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
pub fn snapshot_digests(
    identity: &Identity<'_>,
    extra_paths: &[String],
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
        let additional = crate::producers::inventory::supplemental_paths(&tracked);
        let all_paths: Vec<_> = tracked.union(&additional).cloned().collect();
        let mut hashed = hash::hash_all_paths(&root, &all_paths)?;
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
