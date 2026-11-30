// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Measure the current bytes of each selected path, independent of language facts (AD-1870).

use archkeel_facts::data::file_sizes::FileSizes;
use archkeel_pytext::line_count;

use crate::{git, repository::Root};

pub(crate) fn measure(
    root: &Root,
    include: &[String],
    exclude: &[String],
    max_lines: u64,
    max_bytes: u64,
) -> FileSizes {
    let mut found = FileSizes {
        max_lines,
        ..FileSizes::default()
    };
    let listing = match git::files(root.path(), include, exclude) {
        Ok(listing) => listing,
        Err(error) => {
            found.listing_error = Some(format!("cannot list source files: {error}"));
            return found;
        }
    };
    if !listing.status.success() || !listing.stderr.is_empty() {
        found.listing_error = Some("Git could not list every source file".to_owned());
    }
    for bytes in listing
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let Ok(path) = std::str::from_utf8(bytes) else {
            found.listing_error = Some("a listed source path is not UTF-8".to_owned());
            continue;
        };
        match root.read(path, max_bytes) {
            Ok(Some((_, bytes))) => match std::str::from_utf8(&bytes) {
                Ok(text) => {
                    found.lines.insert(path.to_owned(), line_count(text));
                }
                Err(_) => found.unreadable.push(path.to_owned()),
            },
            Ok(None) | Err(_) => found.unreadable.push(path.to_owned()),
        }
    }
    found.unreadable.sort();
    found.unreadable.dedup();
    found
}
