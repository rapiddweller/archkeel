// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The parts of a system (AD-3405, D1 and D2).
//!
//! A part is a component of the contract tree whose directory holds an `archkeel.toml`: the tree says which
//! directory is the component, and that directory holds the measurement configuration (its scan roots). A part
//! scan reads the WHOLE contract tree and collects the facts of its own roots. Which rules the scan can decide is
//! not placed here: Eval reads UNKNOWN for each rule whose components lie outside the evidence (`needed.rs`).

use archkeel_contract::policy::{ContractTree, ReadFailure, TreeReader};

/// One part: the id of its component and its directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) id: String,
    pub(crate) dir: String,
}

const CONFIG_FILE: &str = "archkeel.toml";

/// The parts of the tree: each component whose directory holds an `archkeel.toml`. A component with no such
/// file is not a part: a scan that is not at its directory does not reach it.
///
/// # Errors
/// A configuration that cannot be read.
pub(crate) fn parts_of(tree: &ContractTree, reader: &impl TreeReader) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    for component in tree.comparison().clone().components() {
        let Some(dir) = component.path().as_deref().filter(|dir| !dir.is_empty()) else {
            continue;
        };
        let file = format!("{dir}/{CONFIG_FILE}");
        match reader.read(&file) {
            Ok(None) | Err(ReadFailure::Escape) => {}
            Ok(Some(_)) => parts.push(Part {
                id: component.id().as_text().to_owned(),
                dir: dir.to_owned(),
            }),
            Err(failure) => return Err(format!("{file} cannot be read: {failure:?}")),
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
