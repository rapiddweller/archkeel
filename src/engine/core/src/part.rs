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
use archkeel_runner::Refusal;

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

fn read_file(reader: &impl TreeReader, path: &str) -> Result<Option<Vec<u8>>, String> {
    match reader.read(path) {
        Ok(bytes) => Ok(bytes),
        Err(ReadFailure::Escape) => Ok(None),
        Err(failure) => Err(format!("{path} cannot be read: {failure:?}")),
    }
}

fn file_exists(reader: &impl TreeReader, path: &str) -> Result<bool, String> {
    Ok(read_file(reader, path)?.is_some())
}

fn scan_covers_dir(scan: &ScanScope, dir: &str) -> bool {
    scan.roots().iter().any(|root| {
        let clean = root.trim_start_matches("./").trim_end_matches('/');
        clean == "." || clean == dir || is_ancestor_dir(clean, dir)
    })
}

/// Delegate standalone project-manifest detection to the single authoritative resolver in
/// `archkeel-runner` so Core never hardcodes languages or duplicates manifest rules (OD-4).
fn standalone_project_roots(
    reader: &impl TreeReader,
    directories: Option<&archkeel_runner::ContractDirectories>,
    dir: &str,
    id: &str,
) -> Result<Option<Vec<String>>, Refusal> {
    if directories.is_none() {
        let cargo = if dir.is_empty() {
            "Cargo.toml".to_owned()
        } else {
            format!("{dir}/Cargo.toml")
        };
        if file_exists(reader, &cargo).map_err(Refusal::contract)? {
            return Err(Refusal::contract(format!(
                "cannot read {cargo}: cargo metadata requires a filesystem directory"
            )));
        }
        return Ok(None);
    }
    archkeel_runner::LanguagePrepared::standalone_project_roots(dir, id, directories)
}

fn normalize_rel(path: &str) -> &str {
    let clean = path.trim_start_matches("./").trim_end_matches('/');
    if clean == "." {
        ""
    } else {
        clean
    }
}

fn is_covered_by_child(detected_root: &str, child_parts: &[Part]) -> bool {
    let det = normalize_rel(detected_root);
    !det.is_empty()
        && child_parts
            .iter()
            .any(|part| part.dir == det || is_ancestor_dir(&part.dir, det))
}

fn overlaps_any_child(detected_root: &str, child_parts: &[Part]) -> bool {
    let det = normalize_rel(detected_root);
    child_parts.iter().any(|part| {
        det.is_empty()
            || part.dir == det
            || is_ancestor_dir(&part.dir, det)
            || is_ancestor_dir(det, &part.dir)
    })
}

/// Decide whether a root standalone project is owned entirely by child parts (container root),
/// completely disjoint from child parts (include root), or partially overlapping (refuse).
fn resolve_root_standalone(
    root_id: &str,
    detected_roots: &[String],
    parts: &mut Vec<Part>,
) -> Result<(), Refusal> {
    if !parts.is_empty()
        && detected_roots
            .iter()
            .all(|root| is_covered_by_child(root, parts))
    {
        return Ok(());
    }
    if detected_roots
        .iter()
        .any(|root| overlaps_any_child(root, parts))
    {
        return Err(Refusal::no_single_project(format!(
            "root component {root_id} has a standalone project ({}) that partially overlaps child \
             parts; declare explicit scan in .archkeel.json",
            detected_roots.join(", ")
        )));
    }
    parts.insert(
        0,
        Part {
            id: root_id.to_owned(),
            dir: String::new(),
            config_path: None,
            scan: None,
        },
    );
    Ok(())
}

/// The parts of the tree: each component that declares `scan`, holds an `archkeel.toml`, or sits
/// at an unambiguous standalone project manifest directory (with no ancestor part).
///
/// # Errors
/// A configuration or manifest that cannot be read, or an ambiguous multi-language part directory.
pub(crate) fn parts_of(
    tree: &ContractTree,
    reader: &impl TreeReader,
    directories: Option<&archkeel_runner::ContractDirectories>,
) -> Result<Vec<Part>, Refusal> {
    #[cfg(test)]
    PART_DISCOVERIES.with(|count| count.set(count.get() + 1));

    let mut parts: Vec<Part> = Vec::new();
    let root_component = tree
        .comparison()
        .components()
        .iter()
        .find(|component| component.path().as_deref().unwrap_or("").is_empty());
    let mut root_has_toml = false;
    let mut root_scan: Option<ScanScope> = None;
    if let Some(root) = root_component {
        let toml_bytes = read_file(reader, CONFIG_FILE).map_err(Refusal::contract)?;
        root_has_toml = toml_bytes.is_some();
        let has_part_toml = toml_bytes
            .as_deref()
            .is_some_and(|bytes| !archkeel_runner::LanguagePrepared::is_empty_scan_stub(bytes));
        root_scan = root.scan().clone();
        if root_scan.is_some() || has_part_toml {
            parts.push(Part {
                id: root.id().as_text().to_owned(),
                dir: String::new(),
                config_path: root_has_toml.then(|| CONFIG_FILE.to_owned()),
                scan: root_scan.clone(),
            });
        }
    }
    for component in tree.comparison().components() {
        let dir = component.path().as_deref().unwrap_or("");
        if dir.is_empty() {
            continue;
        }
        let file = format!("{dir}/{CONFIG_FILE}");
        let has_toml = file_exists(reader, &file).map_err(Refusal::contract)?;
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
        let covered_by_ancestor = parts.iter().any(|part| is_ancestor_dir(&part.dir, dir))
            || root_scan
                .as_ref()
                .is_some_and(|scope| scan_covers_dir(scope, dir));
        if !covered_by_ancestor
            && standalone_project_roots(reader, directories, dir, component.id().as_text())?
                .is_some()
        {
            parts.push(Part {
                id: component.id().as_text().to_owned(),
                dir: dir.to_owned(),
                config_path: None,
                scan: None,
            });
        }
    }
    if !root_has_toml && root_scan.is_none() {
        if let Some(root) = root_component {
            if let Some(detected_roots) =
                standalone_project_roots(reader, directories, "", root.id().as_text())?
            {
                resolve_root_standalone(root.id().as_text(), &detected_roots, &mut parts)?;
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
#[path = "../tests/unit/part_tests.rs"]
mod tests;
