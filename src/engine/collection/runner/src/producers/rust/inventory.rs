// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Additional source paths required by Rust toolchain identity.

use std::collections::BTreeSet;

pub(super) fn sibling_lock(path: &str) -> Option<String> {
    match path {
        "Cargo.toml" => Some("Cargo.lock".to_owned()),
        _ => path
            .strip_suffix("/Cargo.toml")
            .map(|dir| format!("{dir}/Cargo.lock")),
    }
}

/// Include ignored and missing locks in the same contained read as listed files.
pub(crate) fn supplemental_paths(paths: &BTreeSet<String>) -> BTreeSet<String> {
    paths.iter().filter_map(|path| sibling_lock(path)).collect()
}
