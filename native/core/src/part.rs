// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The parts of a system (AD-3405, D1 and D2).
//!
//! A part is a component of the contract tree that declares `scan` in its `.archkeel.json`, holds
//! an optional `archkeel.toml` in its directory, or sits at a standalone single-language project
//! manifest directory with no ancestor part. A part scan reads the WHOLE contract tree and
//! collects the facts of its own roots. Which rules the scan can decide is not placed here: Eval
//! reads UNKNOWN for each rule whose components lie outside the evidence (`needed.rs`).

#[cfg(test)]
use std::cell::Cell;

use archkeel_contract::policy::{ContractTree, ReadFailure, TreeReader};
use archkeel_contract::ScanScope;

/// One part: its component id, repository-relative directory, optional `archkeel.toml` path, and
/// optional contract `scan` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) id: String,
    pub(crate) dir: String,
    pub(crate) config_path: Option<String>,
    pub(crate) scan: Option<ScanScope>,
}

const CONFIG_FILE: &str = "archkeel.toml";

#[cfg(test)]
thread_local! {
    static PART_DISCOVERIES: Cell<usize> = const { Cell::new(0) };
}

/// Number of `parts_of` discoveries executed on this test thread.
#[cfg(test)]
pub(crate) fn part_discovery_count() -> usize {
    PART_DISCOVERIES.get()
}

fn is_ancestor_dir(parent: &str, child: &str) -> bool {
    !parent.is_empty()
        && child
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn join_rel(dir: &str, file: &str) -> String {
    if dir.is_empty() {
        file.to_owned()
    } else {
        format!("{dir}/{file}")
    }
}

fn file_exists(reader: &impl TreeReader, path: &str) -> Result<bool, String> {
    match reader.read(path) {
        Ok(Some(_)) => Ok(true),
        Ok(None) | Err(ReadFailure::Escape) => Ok(false),
        Err(failure) => Err(format!("{path} cannot be read: {failure:?}")),
    }
}

/// Detect whether `dir` holds a single unambiguous project manifest without guessing across
/// multiple languages.
fn has_standalone_manifest(reader: &impl TreeReader, dir: &str, id: &str) -> Result<bool, String> {
    let mut languages: Vec<&str> = Vec::new();
    if file_exists(reader, &join_rel(dir, "Cargo.toml"))? {
        languages.push("rust");
    }
    if file_exists(reader, &join_rel(dir, "tsconfig.json"))? {
        languages.push("typescript");
    }
    if file_exists(reader, &join_rel(dir, "pubspec.yaml"))? {
        languages.push("dart");
    }
    if file_exists(reader, &join_rel(dir, "pyproject.toml"))?
        || file_exists(reader, &join_rel(dir, "setup.py"))?
    {
        languages.push("python");
    }
    match languages.len() {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!(
            "part {id} in {} has an ambiguous project layout ({}); declare scan in .archkeel.json or provide {CONFIG_FILE}",
            if dir.is_empty() { "." } else { dir },
            languages.join(", ")
        )),
    }
}

/// The parts of the tree: each component that declares `scan`, holds an `archkeel.toml`, or sits
/// at an unambiguous standalone project manifest directory (with no ancestor part).
///
/// # Errors
/// A configuration or manifest that cannot be read, or an ambiguous multi-language part directory.
pub(crate) fn parts_of(tree: &ContractTree, reader: &impl TreeReader) -> Result<Vec<Part>, String> {
    #[cfg(test)]
    PART_DISCOVERIES.with(|count| count.set(count.get() + 1));

    let mut parts: Vec<Part> = Vec::new();
    let mut root_component = None;
    for component in tree.comparison().components() {
        let dir = component.path().as_deref().unwrap_or("");
        if dir.is_empty() {
            root_component = Some(component);
            continue;
        }
        let file = format!("{dir}/{CONFIG_FILE}");
        let has_toml = file_exists(reader, &file)?;
        let scan = component.scan().clone();
        if scan.is_some() || has_toml {
            parts.push(Part {
                id: component.id().as_text().to_owned(),
                dir: dir.to_owned(),
                config_path: has_toml.then_some(file),
                scan,
            });
            continue;
        }
        let covered_by_ancestor = parts.iter().any(|part| is_ancestor_dir(&part.dir, dir));
        if !covered_by_ancestor && has_standalone_manifest(reader, dir, component.id().as_text())? {
            parts.push(Part {
                id: component.id().as_text().to_owned(),
                dir: dir.to_owned(),
                config_path: None,
                scan: None,
            });
        }
    }
    if parts.is_empty() {
        if let Some(root) = root_component {
            let has_toml = file_exists(reader, CONFIG_FILE)?;
            let scan = root.scan().clone();
            if scan.is_some()
                || has_toml
                || has_standalone_manifest(reader, "", root.id().as_text())?
            {
                parts.push(Part {
                    id: root.id().as_text().to_owned(),
                    dir: String::new(),
                    config_path: has_toml.then(|| CONFIG_FILE.to_owned()),
                    scan,
                });
            }
        }
    }
    Ok(parts)
}

/// The part of a configuration that lies in `dir`: its index among `parts`.
///
/// # Errors
/// No component of the tree holds the directory, or its component has no configuration of its own.
pub(crate) fn part_at(parts: &[Part], dir: &str) -> Result<usize, String> {
    parts.iter().position(|part| part.dir == dir).ok_or_else(|| {
        format!(
            "the configuration in {dir} belongs to no part: no component of the contract tree has this directory \
             and an {CONFIG_FILE}"
        )
    })
}

#[cfg(test)]
#[path = "part_tests.rs"]
mod tests;
