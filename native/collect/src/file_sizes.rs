// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Measure the current bytes of each selected path, independent of language facts (AD-1870).
//!
//! Physical file facts (directory listing per unique `(include, exclude)` scope and line count per
//! unique matched path) are separated from rule consumption so multiple `file_size` rules share
//! both listings and disk reads while preserving per-rule `max_lines`, `unreadable`, and
//! `listing_error`.

use std::collections::BTreeMap;

use archkeel_facts::data::file_sizes::{FileSizeInventory, FileSizes};
use archkeel_pytext::line_count;

#[cfg(feature = "test-prep-count")]
use std::sync::atomic::AtomicUsize;

use crate::{git, repository::Root};

#[cfg(feature = "test-prep-count")]
static LISTING_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "test-prep-count")]
static READ_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Number of `git ls-files` invocations performed by file-size measurement under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn listing_count() -> usize {
    crate::identity::prep_count::get(&LISTING_COUNT)
}

/// Number of unique file reads performed by file-size measurement under `test-prep-count`.
#[cfg(feature = "test-prep-count")]
pub(crate) fn read_count() -> usize {
    crate::identity::prep_count::get(&READ_COUNT)
}

struct ListedPaths {
    paths: Vec<String>,
    listing_error: Option<String>,
}

fn list_scope(root: &Root, include: &[String], exclude: &[String]) -> ListedPaths {
    #[cfg(feature = "test-prep-count")]
    crate::identity::prep_count::bump(&LISTING_COUNT);
    let listing = match git::files(root.path(), include, exclude) {
        Ok(listing) => listing,
        Err(error) => {
            return ListedPaths {
                paths: Vec::new(),
                listing_error: Some(format!("cannot list source files: {error}")),
            };
        }
    };
    let mut listing_error = (!listing.status.success() || !listing.stderr.is_empty())
        .then(|| "Git could not list every source file".to_owned());
    let mut paths = Vec::new();
    for bytes in listing
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        match std::str::from_utf8(bytes) {
            Ok(path) => paths.push(path.to_owned()),
            Err(_) => listing_error = Some("a listed source path is not UTF-8".to_owned()),
        }
    }
    ListedPaths {
        paths,
        listing_error,
    }
}

fn read_lines(root: &Root, path: &str, max_bytes: u64) -> Option<u64> {
    #[cfg(feature = "test-prep-count")]
    crate::identity::prep_count::bump(&READ_COUNT);
    match root.read(path, max_bytes) {
        Ok(Some((_, bytes))) => std::str::from_utf8(&bytes).ok().map(line_count),
        Ok(None) | Err(_) => None,
    }
}

pub(crate) fn measure(
    root: &Root,
    include: &[String],
    exclude: &[String],
    max_lines: u64,
    max_bytes: u64,
) -> FileSizes {
    let mut batch = measure_batch(root, &[("", include, exclude, max_lines)], max_bytes);
    batch.remove("").unwrap_or(FileSizes {
        max_lines,
        ..FileSizes::default()
    })
}

/// Measure all `file_size` rules in one batch, memoizing listings per unique `(include, exclude)`
/// scope and line counts per unique matched file path.
pub(crate) fn measure_batch(
    root: &Root,
    rules: &[(&str, &[String], &[String], u64)],
    max_bytes: u64,
) -> FileSizeInventory {
    let mut scopes: BTreeMap<(&[String], &[String]), ListedPaths> = BTreeMap::new();
    let mut line_counts: BTreeMap<String, Option<u64>> = BTreeMap::new();
    let mut inventory = FileSizeInventory::new();

    for &(id, include, exclude, max_lines) in rules {
        let listed = scopes
            .entry((include, exclude))
            .or_insert_with(|| list_scope(root, include, exclude));
        let mut found = FileSizes {
            max_lines,
            listing_error: listed.listing_error.clone(),
            ..FileSizes::default()
        };
        for path in &listed.paths {
            let count = match line_counts.get(path) {
                Some(cached) => *cached,
                None => {
                    let measured = read_lines(root, path, max_bytes);
                    line_counts.insert(path.clone(), measured);
                    measured
                }
            };
            match count {
                Some(lines) => {
                    found.lines.insert(path.clone(), lines);
                }
                None => found.unreadable.push(path.clone()),
            }
        }
        found.unreadable.sort();
        found.unreadable.dedup();
        inventory.insert(id.to_owned(), found);
    }
    inventory
}
