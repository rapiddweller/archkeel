// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run of the scan entry (D1): the parts of the contract tree, each collected with its own `archkeel.toml`,
//! joined into one model, and evaluated once. A child of `scan`: the entry owns the request and the single-part scan.
//! This file collects the parts; the join is `Graph::join`, and every conformance decision is Eval's.

use std::collections::BTreeMap;

use archkeel_collect::ContractFiles;

use super::*;
use crate::contract_operation::RepositoryReader;
use crate::dual_run::{Collect, ExtraPart};

/// Refuse the whole run by name: a missing or failed part is never a reduced scope.
fn stopped(request: &ScanRequest, reason: &str) -> Result<Answered, crate::refusal::Error> {
    refused(request, reason).map_err(Into::into)
}

/// The digest of each contract file of a part's tree, by repository path.
fn contract_files(path: &str, tree: &Usable) -> BTreeMap<String, String> {
    std::iter::once((path.to_owned(), tree.root.digest().as_text().to_owned()))
        .chain(
            tree.node_files
                .iter()
                .filter(|(file, _)| file != path)
                .cloned(),
        )
        .collect()
}

/// The parts of the tree and their configurations, or the reason that the tree has none.
fn parts_of_tree(identity: &Identity<'_>) -> Result<Vec<crate::part::Part>, String> {
    let reader = RepositoryReader(
        ContractFiles::directory(identity, MAX_BYTES).map_err(|refusal| refusal.to_string())?,
    );
    let tree = archkeel_contract::policy::assemble_directory_tree(&reader)
        .map_err(|error| format!("the contract tree: {error}"))?;
    let parts = crate::part::parts_of(&tree, &reader)?;
    if parts.is_empty() {
        return Err(
            "the contract tree holds no part: no component directory holds an archkeel.toml"
                .to_owned(),
        );
    }
    Ok(parts)
}

pub(super) fn parts_run(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    if request.baseline.is_some() || request.write_baseline || request.part_of.is_some() {
        return stopped(
            request,
            "system: a system run takes no baseline and is no part of a system",
        );
    }
    let parts = match parts_of_tree(identity) {
        Ok(parts) => parts,
        Err(reason) => return stopped(request, &format!("system: {reason}")),
    };
    let mut prepared = Vec::with_capacity(parts.len());
    for part in &parts {
        let config = format!("{}/archkeel.toml", part.dir);
        let part_identity = Identity {
            config: &config,
            ..*identity
        };
        match scan_contracts::preflight(
            &part_identity,
            MAX_BYTES,
            request.root_only,
            request.explorer,
            clock,
        ) {
            Ok(Ok(ready)) => prepared.push((part.id.clone(), ready)),
            Ok(Err(refusal)) => {
                return stopped(request, &format!("system: part {}: {refusal}", part.id))
            }
            Err(error) => return stopped(request, &format!("system: part {}: {error}", part.id)),
        }
    }
    for (id, ready) in &prepared {
        if let Err(error) = ready.collector.check_inputs() {
            return stopped(request, &format!("system: part {id}: {error}"));
        }
    }
    let mut scans = Vec::with_capacity(prepared.len());
    for (id, ready) in prepared {
        let PreparedScan {
            collector,
            contracts,
        } = ready;
        match collector.collect(clock, request.explorer) {
            Ok(scanned) => scans.push((id, scanned, contracts)),
            Err(refusal) => return stopped(request, &format!("system: part {id}: {refusal}")),
        }
    }
    let mut scans = scans.into_iter();
    let Some((primary_id, primary, contracts)) = scans.next() else {
        return stopped(request, "system: the contract tree holds no part");
    };
    let others: Vec<ExtraPart> = scans
        .map(|(id, scanned, (tree, _))| extra_part(request, id, scanned, &tree))
        .collect();
    let evaluated = decide(
        primary,
        contracts,
        request,
        None,
        None,
        None,
        Some((primary_id, others)),
        clock,
    )?;
    evaluated.publish(clock, true).map_err(Into::into)
}

/// A further part: its reply, the settings that its trust decided, and the request that the core derived for it.
fn extra_part(request: &ScanRequest, id: String, scanned: Scanned, tree: &Usable) -> ExtraPart {
    let collector = scanned.collector();
    let file_sizes = scan_contracts::file_sizes(&scanned, tree, MAX_BYTES);
    let entry_points = request.explorer.then(|| scanned.entry_points()).flatten();
    let Scanned {
        roots,
        namespace,
        contract,
        request: collection,
        reply,
        ..
    } = scanned;
    let path = contract.map(|(path, _)| path).unwrap_or_default();
    let target = reply.reply().facts.runtime.target_description.clone();
    let trust = in_process(collector, file_sizes)(namespace.clone(), Some(&reply));
    ExtraPart {
        id,
        namespace,
        trust,
        roots,
        snapshot: collection.snapshot.clone(),
        entry_points,
        collect: Collect::Derived {
            contract_files: contract_files(&path, tree),
            request: collection,
            target,
        },
        reply,
    }
}
