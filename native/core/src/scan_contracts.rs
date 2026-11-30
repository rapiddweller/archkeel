// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the inside contracts and checked launch inputs of a scan contract.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_collect::{Over, Scanned};
use archkeel_contract::window_patterns::PatternScope;
use archkeel_contract::Rule;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::identity::sha256_hex;

use crate::contract::{ContractInput, ContractState, InsideFile, Usable, MAX_INSIDE_FILES};

/// The bounds of the shell on the inside contracts (AD-379).
const MAX_ROUNDS: usize = 901;

pub(crate) fn file_sizes(
    scanned: &Scanned,
    contract: &Usable,
    max_bytes: u64,
) -> FileSizeInventory {
    std::iter::once(&contract.root)
        .chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        )
        .flat_map(|contract| contract.rules())
        .filter_map(|rule| match rule {
            Rule::FileSize(rule) => Some((
                rule.head().id().as_text().to_owned(),
                scanned.file_sizes(
                    rule.source().include(),
                    rule.source().exclude(),
                    *rule.max_lines(),
                    max_bytes,
                ),
            )),
            _ => None,
        })
        .collect()
}

/// Follow the inside contract references until a round adds no file or the tree is complete.
pub(crate) fn tree(
    scanned: &Scanned,
    max_bytes: u64,
) -> Result<(Vec<InsideFile>, Option<Usable>), String> {
    let (path, bytes) = &scanned.contract;
    let mut sent: Vec<InsideFile> = Vec::new();
    let mut total: u64 = 0;
    for _ in 0..MAX_ROUNDS {
        let input = ContractInput {
            path: path.clone(),
            bytes: bytes.clone(),
            insides: sent.clone(),
        };
        let (state, usable) = crate::contract::answer(input);
        let ContractState::Missing(paths) = state else {
            return Ok((sent, usable));
        };
        let mut added = false;
        for reference in paths {
            if sent.iter().any(|file| file.reference == reference) {
                continue;
            }
            if sent.len() >= MAX_INSIDE_FILES {
                return Err(format!(
                    "the tree needs more than {MAX_INSIDE_FILES} inside contracts"
                ));
            }
            match scanned.read_inside(&reference, max_bytes.saturating_sub(total)) {
                Ok(Some((identity, bytes))) => {
                    total = total.saturating_add(bytes.len() as u64);
                    sent.push(InsideFile {
                        reference,
                        identity,
                        bytes,
                    });
                    added = true;
                }
                Ok(None) => {}
                Err(Over(_)) => {
                    return Err(format!(
                        "the inside contracts hold more than {max_bytes} bytes"
                    ))
                }
            }
        }
        if !added {
            return Ok((sent, None));
        }
    }
    Err(format!("the tree needs more than {MAX_ROUNDS} rounds"))
}

/// The digests and verified absences for the exact paths that approved patterns name.
pub(crate) fn pattern_inputs(
    scanned: &Scanned,
    contract: &Usable,
    max_bytes: u64,
) -> BTreeMap<String, Option<String>> {
    let patterns = contract
        .root
        .declarations()
        .iter()
        .flat_map(|declarations| declarations.window_patterns());
    let browsers: Vec<_> = patterns
        .clone()
        .filter_map(|pattern| pattern.browser.as_ref())
        .collect();
    let paths: BTreeSet<_> = browsers
        .iter()
        .flat_map(|browser| browser.inputs.keys())
        .chain(
            patterns
                .filter_map(|pattern| match &pattern.scope {
                    PatternScope::Bound { .. } => None,
                    PatternScope::NodeLaunch { node_launch } => Some(node_launch),
                })
                .flat_map(|node_launch| node_launch.inputs.keys()),
        )
        .collect();
    let absent: BTreeSet<_> = browsers
        .iter()
        .flat_map(|browser| &browser.absent_inputs)
        .collect();
    let mut remaining = max_bytes;
    let found = paths.into_iter().filter_map(|path| {
        let (identity, bytes) = match scanned.read_inside(path, remaining) {
            Ok(found) => found?,
            Err(Over(_)) => {
                remaining = 0;
                return None;
            }
        };
        remaining = remaining.checked_sub(u64::try_from(bytes.len()).ok()?)?;
        if &identity != path {
            return None;
        }
        Some((path.clone(), Some(sha256_hex(&bytes))))
    });
    found
        .chain(
            absent
                .into_iter()
                .filter(|path| scanned.absent_input(path))
                .map(|path| (path.clone(), None)),
        )
        .collect()
}
