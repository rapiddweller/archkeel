// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the inside contracts and checked launch inputs of a scan contract.

use std::time::Duration;

use archkeel_collect::{Identity, Over, Prepared, Refusal, RefusalKind, Scanned};
use archkeel_contract::Rule;
use archkeel_facts::data::file_sizes::FileSizeInventory;

use crate::capability::Capability;
use crate::contract::{self, Usable, MAX_INSIDE_FILES};
use crate::refusal::Error;

pub(super) struct PreparedScan {
    pub(super) collector: Prepared,
    pub(super) contracts: (Usable, u64),
}

/// A part with unavailable preparation inputs can still have an UNKNOWN frame.
pub(super) type Preflight = Result<PreparedScan, Refusal>;

pub(super) fn preflight(
    identity: &Identity<'_>,
    max_bytes: u64,
    root_only: bool,
    explorer: bool,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Preflight, Error> {
    let collector = match Prepared::prepare(identity, max_bytes, clock, explorer) {
        Ok(prepared) => prepared,
        Err(refusal) => match refusal.kind {
            RefusalKind::Contract | RefusalKind::ParseWork => return Err(Error::Refused(refusal)),
            RefusalKind::Unsupported => return Ok(Err(refusal)),
        },
    };
    let contracts = prepared_tree(&collector, max_bytes, root_only)?;
    if let Some(reason) = Capability::refusal_for(
        collector.language,
        !collector.rust_facts_configured,
        &contracts.0,
    ) {
        return Err(Error::contract(reason));
    }
    Ok(Ok(PreparedScan {
        collector,
        contracts,
    }))
}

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
fn prepared_tree(
    prepared: &Prepared,
    max_bytes: u64,
    root_only: bool,
) -> Result<(Usable, u64), Error> {
    let (path, bytes) = &prepared.contract;
    let (mut count, mut total, mut exceeded) = (0, 0u64, None);
    let tree = contract::scan_tree(path, bytes, |reference| {
        if root_only || exceeded.is_some() {
            return None;
        }
        if count == MAX_INSIDE_FILES {
            exceeded = Some(format!(
                "the tree needs more than {MAX_INSIDE_FILES} inside contracts"
            ));
            return None;
        }
        match prepared.read_inside(reference, max_bytes - total) {
            Ok(Some((identity, bytes))) => {
                total += bytes.len() as u64;
                count += 1;
                Some((identity, bytes))
            }
            Ok(None) => None,
            Err(Over(_)) => {
                exceeded = Some(format!(
                    "the inside contracts hold more than {max_bytes} bytes"
                ));
                None
            }
        }
    });
    match exceeded {
        Some(reason) => Err(Error::contract(reason)),
        None => tree.map(|tree| (tree, total)).map_err(Error::contract),
    }
}
