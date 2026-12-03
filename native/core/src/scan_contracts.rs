// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the inside contracts and checked launch inputs of a scan contract.

use archkeel_collect::{Over, Scanned};
use archkeel_contract::Rule;
use archkeel_facts::data::file_sizes::FileSizeInventory;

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

/// Follow the inside contract references before collection.
pub(crate) fn prepared_tree(
    prepared: &archkeel_collect::Prepared,
    max_bytes: u64,
) -> Result<(Vec<InsideFile>, Option<Usable>), crate::refusal::Error> {
    read_tree(&prepared.contract, max_bytes, |path, budget| {
        prepared.read_inside(path, budget)
    })
}

fn read_tree(
    contract: &(String, Vec<u8>),
    max_bytes: u64,
    read: impl Fn(&str, u64) -> Result<Option<(String, Vec<u8>)>, Over>,
) -> Result<(Vec<InsideFile>, Option<Usable>), crate::refusal::Error> {
    let (path, bytes) = contract;
    let mut sent: Vec<InsideFile> = Vec::new();
    let mut total: u64 = 0;
    for _ in 0..MAX_ROUNDS {
        let input = ContractInput {
            path: path.clone(),
            bytes: bytes.clone(),
            insides: sent.clone(),
        };
        let (state, usable) = crate::contract::answer(input);
        let paths = match state {
            ContractState::Missing(paths) => paths,
            ContractState::Parsed(_) => return Ok((sent, usable)),
            ContractState::Refused(_) => return Ok((sent, usable)),
            ContractState::Retired(reason) => {
                return Err(crate::refusal::Error::Refused(archkeel_collect::Refusal {
                    part: "contract",
                    reason,
                    kind: archkeel_collect::RefusalKind::Unsupported,
                }));
            }
        };
        let mut added = false;
        for reference in paths {
            if sent.iter().any(|file| file.reference == reference) {
                continue;
            }
            if sent.len() >= MAX_INSIDE_FILES {
                return Err(format!(
                    "the tree needs more than {MAX_INSIDE_FILES} inside contracts"
                )
                .into());
            }
            match read(&reference, max_bytes.saturating_sub(total)) {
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
                    return Err(
                        format!("the inside contracts hold more than {max_bytes} bytes").into(),
                    )
                }
            }
        }
        if !added {
            return Ok((sent, None));
        }
    }
    Err(format!("the tree needs more than {MAX_ROUNDS} rounds").into())
}
