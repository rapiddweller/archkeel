// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The digested inputs of a survey and its source digest, as `collect._inputs` gives them.
//!
//! The inputs include selected files, inspected outside sources and the project's settings.
//! The source digest is SHA-256 over `path \0 bytes \0` of each input, in the order of the paths.
//! A file that cannot be read is no input; the source tree cannot read a file over 4 MiB (AD-319).

use std::collections::BTreeMap;

use archkeel_facts::envelope::{Input, Role};
use archkeel_facts::identity::{sha256_hex, Sha256Stream};
use archkeel_source::SourceTree;

pub(crate) const PYPROJECT: &str = "pyproject.toml";

/// The inputs, sorted by path, and the source digest.
pub(crate) fn inputs(
    source_tree: &mut SourceTree,
    selected: &[String],
    parsed: &[Input],
    manifest: &str,
) -> (Vec<Input>, String) {
    let mut paths: BTreeMap<_, _> = selected
        .iter()
        .map(|rel| (rel.as_str(), Role::Selected))
        .collect();
    for input in parsed {
        paths.entry(input.path.as_str()).or_insert(Role::Resolution);
    }
    if source_tree.is_file(manifest) {
        paths.entry(manifest).or_insert(Role::Resolution);
    }
    let mut source = Sha256Stream::default();
    let mut found = Vec::new();
    for (rel, role) in paths {
        let raw = match source_tree.read(rel) {
            Some(raw) => raw,
            None => continue,
        };
        found.push(Input {
            digest: sha256_hex(&raw),
            path: rel.to_owned(),
            role,
        });
        source.update(rel.as_bytes());
        source.update(b"\0");
        source.update(&raw);
        source.update(b"\0");
    }
    (found, source.finish_hex())
}

#[cfg(test)]
#[path = "../tests/unit/inputs_tests.rs"]
mod tests;
