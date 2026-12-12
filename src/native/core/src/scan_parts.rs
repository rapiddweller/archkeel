// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run of the scan entry (D1): one guarded contract tree assembly, one part discovery,
//! one repository survey/Git preparation, and one batch file-size measurement shared across all
//! parts, joined into one model and evaluated once.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use archkeel_collect::{ContractFiles, Identity, LanguagePrepared, PrepareError, Scanned};
use archkeel_contract::policy::NODE_FILE;
use archkeel_facts::data::file_sizes::FileSizeInventory;

use super::decision::{decide, refused, ScanRequest, MAX_BYTES};
use super::trust_scan::in_process_shared;
use crate::contract::Usable;
use crate::dual_run::{Answered, Collect, ExtraPart};
use crate::scan_contracts::{self, AuthoritativeTree};

/// Refuse the whole run by name: a missing or failed part is never a reduced scope.
fn stopped(request: &ScanRequest, reason: &str) -> Result<Answered, crate::refusal::Error> {
    refused(request, reason).map_err(Into::into)
}

/// The digest of each contract file of the validated tree, by repository path.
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

fn prepare_system_parts(
    request: &ScanRequest,
    identity: &Identity<'_>,
) -> Result<(Usable, Vec<(String, LanguagePrepared)>), String> {
    let directories =
        ContractFiles::directory(identity, MAX_BYTES).map_err(|refusal| refusal.to_string())?;
    let (directories, auth) = scan_contracts::load_authoritative_tree(directories)
        .map_err(|error| error.reason().to_owned())?;
    let AuthoritativeTree {
        usable,
        root_bytes,
        parts,
        ..
    } = auth;
    if parts.is_empty() {
        return Err(
            "the contract tree holds no part: no component directory declares scan or holds an archkeel.toml"
                .to_owned(),
        );
    }
    let repo = ContractFiles::prepare_repository(
        &directories,
        identity,
        (NODE_FILE.to_owned(), root_bytes),
    )
    .map_err(|refusal| refusal.to_string())?;
    let mut prepared = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        let config_source = part.config_path.as_deref().map(|path| (path, false));
        let declared_scan = part.scan.as_ref().map(scan_contracts::scan_tuple);
        let mut collector = LanguagePrepared::prepare_part(
            &repo,
            &part.dir,
            config_source,
            declared_scan,
            index == 0,
            None::<&fn() -> Duration>,
        )
        .map_err(|error| {
            let reason = match error {
                PrepareError::Input(refusal) | PrepareError::Configuration { refusal, .. } => {
                    refusal.to_string()
                }
            };
            format!("part {}: {reason}", part.id)
        })?;
        if request.code_index {
            collector
                .include_tests(&part.dir)
                .map_err(|why| format!("part {}: {why}", part.id))?;
        }
        scan_contracts::bind_part_capabilities(&mut collector, &usable)
            .map_err(|error| format!("part {}: {}", part.id, error.reason()))?;
        prepared.push((part.id.clone(), collector));
    }
    for (id, collector) in &prepared {
        if let Err(error) = collector.check_inputs() {
            return Err(format!("part {id}: {error}"));
        }
    }
    Ok((usable, prepared))
}

pub(super) fn parts_run(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    let preparing = clock.map(|now| now());
    // Pass no clock into `prepare_system_parts` so this single outer span covers the guarded
    // contract tree assembly, part discovery, repo survey/Git state, every part's config +
    // capability preflight, and `check_inputs` without overlapping `scanned.prepared`.
    let (usable, prepared) = match prepare_system_parts(request, identity) {
        Ok(ready) => ready,
        Err(reason) => return stopped(request, &format!("system: {reason}")),
    };
    let mut prepare_total = clock
        .zip(preparing)
        .map_or(Duration::ZERO, |(now, start)| now().saturating_sub(start));
    let mut producer_prepare_total = Duration::ZERO;
    let mut collect_total = Duration::ZERO;
    let mut validate_total = Duration::ZERO;
    let mut scans = Vec::with_capacity(prepared.len());
    for (id, collector) in prepared {
        #[cfg(test)]
        super::decision::COLLECTION_STARTS.with(|count| count.set(count.get() + 1));
        match collector.collect(clock, request.explorer) {
            Ok(scanned) => {
                // Accumulate every part's disjoint collect-time phases before splitting primary
                // and extra parts so no part's timings are dropped.
                prepare_total += scanned.prepared;
                producer_prepare_total += scanned.producer_prepared;
                collect_total += scanned.collected;
                validate_total += scanned.validated;
                scans.push((id, scanned));
            }
            Err(refusal) => return stopped(request, &format!("system: part {id}: {refusal}")),
        }
    }
    if request.code_index {
        return crate::dual_run::discovered(&scans, true).map_err(Into::into);
    }
    let mut scans = scans.into_iter();
    let Some((primary_id, primary)) = scans.next() else {
        return stopped(request, "system: the contract tree holds no part");
    };
    let preparing_others = clock.map(|now| now());
    // Measure all `file_size` rules once in batch and share via `Arc<FileSizeInventory>` across
    // primary and extra parts (zero duplicate listings or file reads).
    let shared_file_sizes = Arc::new(scan_contracts::file_sizes(&primary, &usable, MAX_BYTES));
    let others: Vec<ExtraPart> = scans
        .map(|(id, scanned)| {
            extra_part(
                request,
                id,
                scanned,
                &usable,
                Arc::clone(&shared_file_sizes),
            )
        })
        .collect();
    prepare_total += clock
        .zip(preparing_others)
        .map_or(Duration::ZERO, |(now, start)| now().saturating_sub(start));
    let mut evaluated = decide(
        primary,
        (usable, 0),
        request,
        Some((primary_id, others)),
        Some(shared_file_sizes),
        clock,
    )?;
    evaluated.timings.prepare += prepare_total;
    evaluated.timings.prepare_repo = evaluated
        .timings
        .prepare
        .saturating_sub(producer_prepare_total);
    evaluated.timings.prepare_producer = producer_prepare_total;
    evaluated.timings.collect += collect_total;
    evaluated.timings.validate += validate_total;
    evaluated.publish(clock, true).map_err(Into::into)
}

/// A further part: its reply, the settings that its trust decided, and the request that the core
/// derived for it. Reuses the shared `Arc<FileSizeInventory>` without re-measuring file sizes.
fn extra_part(
    request: &ScanRequest,
    id: String,
    scanned: Scanned,
    tree: &Usable,
    shared_file_sizes: Arc<FileSizeInventory>,
) -> ExtraPart {
    let collector = scanned.collector();
    let entry_points = request.explorer.then(|| scanned.entry_points()).flatten();
    let Scanned {
        roots,
        namespace,
        contract,
        request: collection,
        reply,
        ..
    } = scanned;
    let path = contract
        .map(|(path, _)| path)
        .unwrap_or_else(|| NODE_FILE.to_owned());
    let target = reply.reply().facts.runtime.target_description.clone();
    let trust = in_process_shared(collector, shared_file_sizes)(namespace.clone(), Some(&reply));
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
