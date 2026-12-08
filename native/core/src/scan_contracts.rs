// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the inside contracts and checked launch inputs of a scan contract.

use std::time::Duration;

use archkeel_collect::{
    ContractFiles, Identity, LanguagePrepared, PrepareError, Refusal, RefusalKind, Scanned,
};
use archkeel_contract::Rule;
use archkeel_facts::data::file_sizes::FileSizeInventory;

use crate::contract::{self, Usable};
use crate::contract_operation::RepositoryReader;
use crate::refusal::Error;

pub(super) struct PreparedScan {
    pub(super) collector: LanguagePrepared,
    pub(super) contracts: (Usable, u64),
}

/// A part with unavailable preparation inputs can still have an UNKNOWN frame.
pub(super) type Preflight = Result<PreparedScan, Refusal>;

#[cfg(test)]
thread_local! {
    pub(crate) static CAPABILITY_DECISIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn preflight(
    identity: &Identity<'_>,
    max_bytes: u64,
    // The request field stays until the schemas are regenerated: no inside contract is followed any more.
    _root_only: bool,
    explorer: bool,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Preflight, Error> {
    let mut collector = match LanguagePrepared::prepare(identity, Some(max_bytes), clock, explorer)
    {
        Ok(prepared) => prepared,
        Err(PrepareError::Configuration { refusal, contract }) => {
            if let Some(files) = contract {
                prepared_tree(&files, max_bytes, identity.config)?;
            }
            return Err(Error::Refused(refusal));
        }
        Err(PrepareError::Input(refusal)) => match refusal.kind {
            RefusalKind::Contract | RefusalKind::ParseWork => return Err(Error::Refused(refusal)),
            RefusalKind::Unsupported => return Ok(Err(refusal)),
        },
    };
    let contract = collector
        .contract
        .as_ref()
        .ok_or_else(|| Error::contract("verification requires a contract"))?;
    let contracts = prepared_tree(contract, max_bytes, identity.config)?;
    let intent = contracts.0.collection_intent();
    #[cfg(test)]
    CAPABILITY_DECISIONS.with(|count| count.set(count.get() + 1));
    let requirements = crate::capability::Capability::requirements(
        collector.language,
        &intent,
        collector.namespace(),
    )
    .map_err(Error::contract)?;
    collector.bind_contract(&requirements);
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
    contract
        .root
        .rules()
        .iter()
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

/// Read the marker-6 contract tree before collection. A file that is no node is refused by name.
fn prepared_tree(
    files: &ContractFiles,
    max_bytes: u64,
    config: &str,
) -> Result<(Usable, u64), Error> {
    let (path, bytes) = &files.file;
    if !contract::is_directory(bytes) {
        return Err(Error::contract(format!(
            "{path}: not a marker-6 contract node (the flat contract file was removed in 5.0; \
             write the contract as `.archkeel.json` nodes)"
        )));
    }
    // The path is the root node (`CONTRACT_FILE`): the key `contract` is removed, so no other path exists.
    let reader = files
        .directories(max_bytes)
        .map_err(|refusal| Error::contract(refusal.to_string()))?;
    let usable = contract::directory_tree(
        &RepositoryReader(reader),
        config.rsplit_once('/').map_or("", |(dir, _)| dir),
    )
    .map_err(Error::contract)?;
    Ok((usable, 0))
}

#[cfg(test)]
mod contract_file_tests {
    /// The collector reads the root node under the name that the contract crate gives it (one name, two crates).
    #[test]
    fn the_collector_and_the_contract_crate_name_one_root_node() {
        assert_eq!(
            archkeel_collect::CONTRACT_FILE,
            archkeel_contract::policy::NODE_FILE
        );
    }
}
