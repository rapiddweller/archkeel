// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run of the scan entry (D1): one guarded contract tree assembly, one part discovery,
//! one repository survey/Git preparation, and one batch file-size measurement shared across all
//! parts, joined into one model and evaluated once.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::phase_timings::{StoreLayer, StoreTiming};

use archkeel_contract::policy::NODE_FILE;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_runner::{
    ContractFiles, GitListing, Identity, LanguagePrepared, PhaseClock, PrepareError, Scanned,
};

use super::decision::{decide, refused, ScanRequest, MAX_BYTES};
use crate::contract::Usable;
use crate::dual_run::{linked_trust, Answered, Collect, ExtraPart};
use crate::scan_contracts::{self, AuthoritativeTree};

/// Refuse the whole run by name: a missing or failed part is never a reduced scope.
fn stopped(request: &ScanRequest, reason: &str) -> Result<Answered, crate::refusal::Error> {
    refused(request, reason).map_err(Into::into)
}

/// The digest of each contract file of the validated tree, by repository path.
pub(crate) fn contract_files(path: &str, tree: &Usable) -> BTreeMap<String, String> {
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
    directories: &archkeel_runner::ContractDirectories,
    auth: &AuthoritativeTree,
    tests: Option<&GitListing>,
) -> Result<Vec<(String, LanguagePrepared)>, String> {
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
        directories,
        identity,
        (NODE_FILE.to_owned(), root_bytes.clone()),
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
            None,
        )
        .map_err(|error| {
            let reason = match error {
                PrepareError::Input(refusal) | PrepareError::Configuration { refusal, .. } => {
                    refusal.to_string()
                }
            };
            format!("part {}: {reason}", part.id)
        })?;
        if let Some(listing) = tests {
            collector
                .include_tests(&part.dir, request.index_options(), listing)
                .map_err(|why| format!("part {}: {why}", part.id))?;
        }
        scan_contracts::bind_part_capabilities(&mut collector, usable)
            .map_err(|error| format!("part {}: {}", part.id, error.reason()))?;
        prepared.push((part.id.clone(), collector));
    }
    LanguagePrepared::prepare_system_inputs(&mut prepared)?;
    Ok(prepared)
}

pub(super) fn parts_run(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&PhaseClock>,
) -> Result<Answered, crate::refusal::Error> {
    let preparing = clock.map(PhaseClock::now);
    // Pass no clock into `prepare_system_parts` so this single outer span covers the guarded
    // contract tree assembly, part discovery, repo survey/Git state, every part's config +
    // capability preflight, and `check_inputs` without overlapping `scanned.prepared`.
    let directories = match ContractFiles::directory(identity, MAX_BYTES) {
        Ok(directories) => directories,
        Err(reason) => return stopped(request, &format!("system: {reason}")),
    };
    let (directories, auth) = match scan_contracts::load_authoritative_tree(directories, true) {
        Ok(tree) => tree,
        Err(error) => return stopped(request, &format!("system: {}", error.reason())),
    };
    let listing = match request.test_listing(identity) {
        Ok(listing) => listing,
        Err(reason) => return stopped(request, &format!("system: {reason}")),
    };
    let prepared =
        match prepare_system_parts(request, identity, &directories, &auth, listing.as_ref()) {
            Ok(ready) => ready,
            Err(reason) => return stopped(request, &format!("system: {reason}")),
        };
    let usable = auth.usable;
    let mut prepare_total = PhaseClock::elapsed(clock, preparing);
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
        return crate::dual_run::discovered(&scans, true, Vec::new()).map_err(Into::into);
    }
    let mut scans = scans.into_iter();
    let Some((primary_id, primary)) = scans.next() else {
        return stopped(request, "system: the contract tree holds no part");
    };
    let preparing_others = clock.map(PhaseClock::now);
    // Measure all `limit` rules once in batch and share via `Arc<FileSizeInventory>` across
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
    prepare_total += PhaseClock::elapsed(clock, preparing_others);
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

pub(crate) fn parts_evaluated(
    auth: AuthoritativeTree,
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&PhaseClock>,
) -> Result<crate::dual_run::EvaluatedScan, crate::refusal::Error> {
    let timing = StoreTiming::new(
        clock.filter(|_| request.timings),
        StoreLayer::BaseVerification,
    );
    let preparing = clock.map(PhaseClock::now);
    let directories =
        ContractFiles::directory(identity, MAX_BYTES).map_err(crate::refusal::Error::Refused)?;
    let listing = request
        .test_listing(identity)
        .map_err(crate::refusal::Error::Refused)?;
    let prepared = prepare_system_parts(request, identity, &directories, &auth, listing.as_ref())
        .map_err(|reason| crate::refusal::Error::Request(format!("system: {reason}")))?;
    let usable = auth.usable;
    let mut prepare_total = PhaseClock::elapsed(clock, preparing);
    let mut producer_prepare_total = Duration::ZERO;
    let mut collect_total = Duration::ZERO;
    let mut validate_total = Duration::ZERO;
    let mut scans = Vec::with_capacity(prepared.len());
    for (part_id, collector) in prepared {
        let scanned = collector
            .collect(clock, request.explorer)
            .map_err(crate::refusal::Error::Refused)?;
        timing.part(Some(&part_id), &scanned);
        prepare_total += scanned.prepared;
        producer_prepare_total += scanned.producer_prepared;
        collect_total += scanned.collected;
        validate_total += scanned.validated;
        scans.push((part_id, scanned));
    }
    let mut scans = scans.into_iter();
    let Some((primary_id, primary)) = scans.next() else {
        return Err(crate::refusal::Error::Request(
            "system: the contract tree holds no part".to_owned(),
        ));
    };
    let preparing_others = clock.map(PhaseClock::now);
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
    prepare_total += PhaseClock::elapsed(clock, preparing_others);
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
    Ok(evaluated)
}

/// Collect per-part Code-layer scans for `scan --store` with `rustc_facts` disabled so Code-layer
/// indexing never triggers compiler builds.
pub(crate) fn parts_code_scans(
    auth: &AuthoritativeTree,
    request: &ScanRequest,
    identity: &Identity<'_>,
    listing: &GitListing,
    clock: Option<&PhaseClock>,
) -> Result<Vec<(String, Scanned)>, crate::refusal::Error> {
    let directories =
        ContractFiles::directory(identity, MAX_BYTES).map_err(crate::refusal::Error::Refused)?;
    let tests = request.code_index.then_some(listing);
    let prepared = prepare_system_parts(request, identity, &directories, auth, tests)
        .map_err(|reason| crate::refusal::Error::Request(format!("system: {reason}")))?;
    // Run at most two collectors at a time. Join both before applying errors in contract order.
    let mut scans = Vec::with_capacity(prepared.len());
    let mut parts = prepared.into_iter();
    while let Some(first) = parts.next() {
        let Some(second) = parts.next() else {
            scans.push(collect_code_part(first, clock)?);
            break;
        };
        let timed = clock.is_some();
        std::thread::scope(|scope| {
            let other = std::thread::Builder::new()
                .spawn_scoped(scope, move || {
                    let local = timed.then(PhaseClock::monotonic);
                    collect_code_part(second, local.as_ref())
                })
                .map_err(|why| {
                    crate::refusal::Error::Request(format!("cannot start Code collector: {why}"))
                })?;
            let left = collect_code_part(first, clock);
            let right = other.join();
            scans.push(left?);
            scans.push(right.map_err(|_| {
                crate::refusal::Error::Request("Code collector panicked".to_owned())
            })??);
            Ok::<_, crate::refusal::Error>(())
        })?;
    }
    Ok(scans)
}

fn collect_code_part(
    (part, collector): (String, LanguagePrepared),
    clock: Option<&PhaseClock>,
) -> Result<(String, Scanned), crate::refusal::Error> {
    let scanned = collector
        .collect_code(clock)
        .map_err(crate::refusal::Error::Refused)?;
    Ok((part, scanned))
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
    let target = reply.facts().runtime.target_description.clone();
    let trust = linked_trust(
        collector,
        shared_file_sizes,
        namespace.clone(),
        Some(&reply),
    );
    ExtraPart {
        id,
        namespace,
        trust,
        roots,
        snapshot: collection.source.clone(),
        entry_points,
        collect: Collect::Derived {
            contract_files: contract_files(&path, tree),
            request: collection,
            target,
        },
        reply,
    }
}
