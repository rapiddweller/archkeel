// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test scope of a 9.0.0 request (AD-313, AD-335).
//!
//! The collector owns the `cfg(test)` rule (`attrs.rs`, `tree.rs`). This module holds the path
//! check that the host also applies: the host refuses a reply that selects a file in a test
//! directory, so the collector must treat each such file as test scope.

use crate::workspace::WorkspaceMembers;
use archkeel_source::paths::{dirname, join};
use std::collections::BTreeSet;

/// `explore_scope.NO_PRODUCTION_SOURCE`: the exclusion removed every file, so the scan is not complete.
pub(crate) const NO_PRODUCTION_SOURCE: &str =
    "No production source files in scope after the test exclusion";

/// `profiles.is_test_source(path, Language.RUST)`: a directory of test, bench or example code.
const TEST_DIRECTORIES: [&str; 5] = ["test", "tests", "__tests__", "benches", "examples"];

/// Whether a directory of `rel` is a test directory.
pub(crate) fn in_test_directory(rel: &str) -> bool {
    let mut parts = rel
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".");
    let _file = parts.next_back();
    parts.any(|part| TEST_DIRECTORIES.contains(&part))
}

#[cfg(test)]
#[path = "../tests/unit/test_scope_tests.rs"]
mod tests;

/// Admit the manifests and test targets of the Cargo packages of the code index.
pub(crate) fn include_code_manifests(files: &mut Vec<String>, members: &mut WorkspaceMembers) {
    // A configured source folder can be below its Cargo package root. The package owns test targets.
    let mut scopes = BTreeSet::new();
    let manifests = members.roots.iter().filter_map(|root| {
        std::iter::successors(Some(root.as_str()), |dir| {
            (!dir.is_empty()).then(|| dirname(dir))
        })
        .find(|dir| members.dirs.contains(*dir))
    });
    for dir in manifests {
        files.push(join(dir, "Cargo.toml"));
        scopes.insert(if dir.is_empty() { "." } else { dir }.to_owned());
    }
    members.roots.extend(scopes);
    let named: BTreeSet<_> = files
        .iter()
        .filter(|file| file.ends_with("Cargo.toml"))
        .map(|file| dirname(file))
        .collect();
    let tests: Vec<_> = members
        .test_targets
        .iter()
        .filter(|(dir, _)| named.contains(dir.as_str()))
        .flat_map(|(_, paths)| paths.iter().cloned())
        .collect();
    files.extend(tests);
    files.sort();
    files.dedup();
}
