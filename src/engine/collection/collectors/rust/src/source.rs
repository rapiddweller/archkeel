// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What is specific to Rust in the read of a source tree. `archkeel-source` owns the reads, the
//! containment, the symlink rule and the size limit; this file only names a failed read and
//! lists the source files below a directory.

use std::collections::BTreeSet;

use archkeel_source::SourceTree;

/// The deepest directory that the walk enters.
const MAX_DEPTH: usize = 128;

/// Read a file as text. The reason of a failure names the file. A path that leaves the source tree
/// is never read: `archkeel-source` refuses it and records a problem, which is a gap.
pub(crate) fn read_text(source_tree: &mut SourceTree, rel: &str) -> Result<String, String> {
    match source_tree.read(rel) {
        Some(bytes) => {
            String::from_utf8(bytes).map_err(|_| format!("File is not valid UTF-8: {rel}"))
        }
        None => Err(source_tree.size_gap(rel).unwrap_or_else(|| {
            format!("Unreadable file, or a path that leaves the snapshot: {rel}")
        })),
    }
}

/// What Cargo writes into its own build output, which no source directory holds.
pub(crate) const BUILD_MARKERS: [&str; 2] = ["CACHEDIR.TAG", ".rustc_info.json"];

/// The files below `rel`, relative to the source tree, sorted. A hidden directory and the build
/// output are not entered: a directory with a Cargo marker file, and the `target` directory
/// beside a `Cargo.toml`. A module directory named `target` is read like any other. A directory is entered once, so a link cannot make a loop.
/// The second list holds each directory below `MAX_DEPTH` that the walk did not enter: its files are not read, so the caller names a gap (#1002).
pub(crate) fn walk(
    source_tree: &mut SourceTree,
    rel: &str,
    inputs: Option<&BTreeSet<String>>,
) -> (Vec<String>, Vec<String>) {
    let mut found = Vec::new();
    let mut deep = Vec::new();
    let mut seen = BTreeSet::new();
    walk_into(
        source_tree,
        rel,
        0,
        inputs,
        &mut seen,
        (&mut found, &mut deep),
    );
    found.sort();
    (found, deep)
}

fn walk_into(
    source_tree: &mut SourceTree,
    rel: &str,
    depth: usize,
    inputs: Option<&BTreeSet<String>>,
    seen: &mut BTreeSet<String>,
    (found, deep): (&mut Vec<String>, &mut Vec<String>),
) {
    // The depth check comes first: a directory that is not entered must not mark its target as seen.
    if depth > MAX_DEPTH {
        deep.push(rel.to_owned());
        return;
    }
    if !seen.insert(source_tree.real(rel).unwrap_or_else(|| rel.to_owned())) {
        return;
    }
    let (files, directories) = source_tree.entries(rel);
    if files
        .iter()
        .any(|name| BUILD_MARKERS.contains(&name.as_str()))
    {
        return;
    }
    let manifest_here = files.iter().any(|name| name == "Cargo.toml");
    let child = |name: &str| archkeel_source::paths::join(rel, name);
    found.extend(
        files
            .iter()
            .map(|name| child(name))
            .filter(|file| inputs.is_none_or(|paths| paths.contains(file))),
    );
    for name in directories {
        if (manifest_here && name == "target") || name.starts_with('.') {
            continue;
        }
        let dir = child(&name);
        // An ignored alias must not mark the real target as seen or consume the depth limit.
        if let Some(paths) = inputs {
            let prefix = format!("{dir}/");
            if !paths
                .range(prefix.clone()..)
                .next()
                .is_some_and(|path| path.starts_with(&prefix))
            {
                continue;
            }
        }
        walk_into(source_tree, &dir, depth + 1, inputs, seen, (found, deep));
    }
}

#[cfg(test)]
#[path = "../tests/unit/source_tests.rs"]
mod tests;
