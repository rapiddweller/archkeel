// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Canonical repository file inventory, compiler identity digest, and definition body digests.

#[path = "source_inventory_hash.rs"]
mod hash;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use archkeel_facts::identity::{inside, sha256_hex};
use serde::Serialize;

use crate::identity::Identity;
use crate::refusal::{refused, Refusal};
use crate::repository;
use crate::rustc_facts::{self, channel, output_of, FactsTools};
use crate::{git, rustc_facts_preparation};

const STORY_EXCLUDE: &str = ".archkeel/stories/*.story.json";
const DRAFT_EXCLUDE: &str = ".archkeel.draft.json";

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
    /// repositories with `Cargo.toml` also hash `cargo --version`.
    pub digest: String,
    /// Number of source entries hashed in `digest`.
    pub file_count: usize,
    /// Sorted `(path, state_or_digest)` for non-contract files in the inventory.
    pub entries: BTreeMap<String, String>,
    /// Sorted `(path, sha256_or_status)` for `Cargo.lock` siblings of `Cargo.toml` manifests.
    pub cargo_lock_digests: BTreeMap<String, String>,
    /// Sorted `(path, sha256_or_status)` for `Cargo.toml` manifests in the inventory.
    pub cargo_manifest_digests: BTreeMap<String, String>,
}

/// Normalized collection-affecting settings for one scan part (zero rule content).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PartPolicy {
    /// Collector profile name (`python`, `dart`, `typescript`, `rust`).
    pub profile: String,
    /// Configured scan roots.
    pub roots: Vec<String>,
    /// Target namespace.
    pub namespace: String,
    /// TypeScript config path.
    pub tsconfig: String,
    /// TypeScript bundler flag.
    pub bundler: bool,
    /// TypeScript assembly manifest path.
    pub assembly_manifest: Option<String>,
    /// TypeScript assembly page path.
    pub assembly_page: Option<String>,
    /// Whether test sources are excluded.
    pub exclude_test_sources: bool,
    /// Target Python version override.
    pub python: Option<String>,
    /// Ambiguous Python import roots flag.
    pub import_roots_ambiguous: bool,
    /// TypeScript declarations flag.
    pub typescript_declarations: bool,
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
    let (head_res, dirty_res, listing_res) = std::thread::scope(|scope| {
        let head_h = scope.spawn(|| git::head(root.path()));
        let dirty_h = scope.spawn(|| git::dirty(root.path()));
        let files_h = scope.spawn(|| {
            git::files(
                root.path(),
                &[],
                &[STORY_EXCLUDE.to_owned(), DRAFT_EXCLUDE.to_owned()],
            )
        });
        (head_h.join(), dirty_h.join(), files_h.join())
    });
    let git_head = head_res
        .map_err(|_| refused("git head", "git head check panicked"))?
        .map_err(|why| refused("git head", why))?;
    let dirty = dirty_res
        .map_err(|_| refused("dirty", "git status check panicked"))?
        .map_err(|why| refused("dirty", why))?;
    let listing = listing_res
        .map_err(|_| refused("collector", "git file listing panicked"))?
        .map_err(|why| refused("collector", format!("cannot list source files: {why}")))?;
    if !listing.status.success() {
        return Err(refused("collector", "cannot list source files with Git"));
    }
    let tracked = collect_tracked_paths(&listing.stdout, identity.config, extra_paths)?;
    let (lock_paths, manifest_paths) = cargo_sibling_paths(&tracked);
    let all_paths: Vec<String> = tracked.union(&lock_paths).cloned().collect();
    let hashed = hash::hash_all_paths(&root, &all_paths)?;
    build_inventory(
        root_text,
        git_head,
        dirty,
        tracked,
        lock_paths,
        manifest_paths,
        hashed,
    )
}

/// Compute `compiler_evidence_key` (`"none"` when `ARCHKEEL_ALLOW_BUILD != "1"`).
pub fn compiler_evidence_key(inventory: &SourceInventory) -> String {
    if !rustc_facts_preparation::build_allowed() {
        return "none".to_owned();
    }
    let driver = rustc_facts::sha256();
    let channel = rustc_facts::channel().unwrap_or("none");
    let host = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    let payload = serde_json::to_vec(&(
        driver,
        channel,
        &inventory.cargo_lock_digests,
        &inventory.cargo_manifest_digests,
        host,
    ))
    .unwrap_or_default();
    sha256_hex(&payload)
}

/// Return the `rust-src` standard library path when installed for the pinned toolchain.
pub fn rust_navigation_available() -> Option<String> {
    let sysroot = output_of(
        &FactsTools::system(),
        &["run", channel()?, "rustc", "--print", "sysroot"],
    )
    .ok()??;
    let path = Path::new(sysroot.trim()).join("lib/rustlib/src/rust/library");
    path.join("std/src/lib.rs")
        .is_file()
        .then(|| path.to_string_lossy().into_owned())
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
        let lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
        for span in file_spans {
            digests.insert(span.id.clone(), hash_span_lines(path, span, &lines)?);
        }
    }
    Ok(digests)
}

fn hash_span_lines(
    path: &str,
    span: &DefinitionBodySpan,
    lines: &[&[u8]],
) -> Result<String, Refusal> {
    if span.start_line == 0 || span.start_line > span.end_line || span.end_line > lines.len() {
        return Err(refused(
            "collector",
            format!("definition {} outside measured source {}", span.id, path),
        ));
    }
    let slice = lines
        .get(span.start_line - 1..span.end_line)
        .ok_or_else(|| refused("collector", "definition span out of range"))?;
    let total_len: usize =
        slice.iter().map(|line| line.len()).sum::<usize>() + slice.len().saturating_sub(1);
    let mut body = Vec::with_capacity(total_len);
    for (idx, line) in slice.iter().enumerate() {
        if idx > 0 {
            body.push(b'\n');
        }
        body.extend_from_slice(line);
    }
    Ok(sha256_hex(&body))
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
        paths.insert(text.to_owned());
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

fn cargo_sibling_paths(tracked: &BTreeSet<String>) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut locks = BTreeSet::new();
    let mut manifests = BTreeSet::new();
    for path in tracked {
        if path == "Cargo.toml" {
            manifests.insert(path.clone());
            locks.insert("Cargo.lock".to_owned());
        } else if let Some(prefix) = path.strip_suffix("/Cargo.toml") {
            manifests.insert(path.clone());
            locks.insert(format!("{prefix}/Cargo.lock"));
        }
    }
    (locks, manifests)
}

fn build_inventory(
    canonical_root: String,
    git_head: String,
    dirty: bool,
    tracked: BTreeSet<String>,
    lock_paths: BTreeSet<String>,
    manifest_paths: BTreeSet<String>,
    mut hashed: HashMap<String, String>,
) -> Result<SourceInventory, Refusal> {
    let mut entries = BTreeMap::new();
    for path in tracked {
        if is_contract_node(&path) {
            continue;
        }
        if let Some(digest) = hashed.get(&path) {
            entries.insert(path, digest.clone());
        }
    }
    let cargo_lock_digests = lock_paths
        .into_iter()
        .filter_map(|p| hashed.get(&p).map(|d| (p, d.clone())))
        .collect();
    let cargo_manifest_digests: BTreeMap<String, String> = manifest_paths
        .into_iter()
        .filter_map(|p| hashed.remove(&p).map(|d| (p, d)))
        .collect();
    let file_count = entries.len();
    let digest = if cargo_manifest_digests.is_empty() {
        let serialized = serde_json::to_vec(&entries)
            .map_err(|why| refused("collector", format!("cannot encode inventory: {why}")))?;
        sha256_hex(&serialized)
    } else {
        // Cargo metadata reads manifests with the active `cargo` binary, so its version belongs
        // in `evidence_key` (via `inventory.digest`).
        let cargo_ver = crate::cargo_metadata::cargo_version()
            .unwrap_or_else(|why| format!("cargo --version unavailable: {why}"));
        let serialized = serde_json::to_vec(&(&entries, cargo_ver))
            .map_err(|why| refused("collector", format!("cannot encode inventory: {why}")))?;
        sha256_hex(&serialized)
    };
    Ok(SourceInventory {
        canonical_root,
        git_head,
        dirty,
        digest,
        file_count,
        entries,
        cargo_lock_digests,
        cargo_manifest_digests,
    })
}

#[cfg(test)]
#[path = "../tests/unit/source_inventory_tests.rs"]
mod tests;
