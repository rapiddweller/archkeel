// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan request of the shell: the core selects and runs the collector (AD-406, AD-881).
//!
//! The shell sends the repository and config paths with the Git state. The request cannot
//! supply collector facts or trust. The core validates the contract tree before collection
//! and sends the typed reply to `dual_run::evaluate`.
//!
//! `Producer::Trusted` requires a collector run with verified provenance. If the core cannot
//! run a collector, the frame gives the reason and carries no verdict.

use std::time::Duration;

use serde::Deserialize;
#[cfg(test)]
use serde_json::Value;

use archkeel_collect::{Identity, Scanned};
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_store::Ingested;

use crate::baseline_frame;
use crate::contract::{RunTree, Usable};
use crate::contract_result::ContractResult;
#[cfg(test)]
use crate::dual_run::CODE_DIGEST;
use crate::dual_run::{self, Answered, Phases, ReplyInput, Run, Shared};
use crate::scan_contracts::{self, Preflight, PreparedScan};

#[path = "scan_system.rs"]
mod system_scan;
pub(crate) use system_scan::in_process;
use system_scan::{baseline_input, part_of, PartOfRequest};

/// The first words of the reason of a reply that the core cannot verify. The shell counts it.
#[cfg(any(test, feature = "harness"))]
pub(crate) use system_scan::PRODUCER_NOT_VERIFIED;
/// The protocol of the scan request.
const PROTOCOL: &str = "archkeel-core-scan-2";
/// The byte bound for scan inputs.
const MAX_BYTES: u64 = 64 << 20;

#[cfg(test)]
thread_local! {
    static COLLECTION_STARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanRequest {
    #[serde(rename = "protocol")]
    _protocol: String,
    mode: ScanMode,
    root: String,
    config: String,
    #[serde(default)]
    git_head: Option<String>,
    #[serde(default)]
    dirty: Option<bool>,
    #[serde(default)]
    root_only: bool,
    #[serde(default)]
    discover_root: bool,
    #[serde(default)]
    html: bool,
    #[serde(default)]
    topology: bool,
    #[serde(default)]
    explorer: bool,
    /// Give the seconds of the phases on standard error (#659). The frame does not change.
    #[serde(default)]
    timings: bool,
    /// The repository path of the baseline file to compare with (AD-546).
    #[serde(default)]
    baseline: Option<String>,
    /// Write the baseline of this run: the frame carries the bytes (AD-546).
    #[serde(default)]
    write_baseline: bool,
    /// The system document that this configuration is a part of, and the page of the system: the
    /// report page names them and links up (E4, #1451).
    #[serde(default)]
    part_of: Option<PartOfRequest>,
    /// The document revision that the caller read, for `contract_edit`.
    #[serde(default)]
    expected_revision: Option<String>,
    /// The typed edit, for `contract_edit`.
    #[serde(default)]
    edit: Option<serde_json::Value>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum ScanMode {
    Run(dual_run::RunMode),
    Contract(ContractMode),
}

#[derive(Clone, Copy, Deserialize)]
enum ContractMode {
    #[serde(rename = "contract_v2")]
    Contract,
    #[serde(rename = "contract")]
    Legacy,
    #[serde(rename = "contract_edit")]
    Edit,
}

pub(crate) enum ScanResult {
    // Both boxed: the two results differ in size by hundreds of bytes.
    Measured(Box<Answered>),
    Contract(Box<ContractResult>),
    Edit(Box<crate::contract_edit::EditResult>),
}

/// Read declared architecture or run collection as specified by the scan request.
pub(crate) fn operation(
    input: &[u8],
    now: &impl Fn() -> Duration,
) -> Result<ScanResult, crate::refusal::Error> {
    let request: ScanRequest = crate::decode::decode(input, PROTOCOL)?;
    let identity = Identity {
        root: &request.root,
        config: &request.config,
        discover_root: request.discover_root,
        git_head: request.git_head.as_deref(),
        dirty: request.dirty,
    };
    match request.mode {
        ScanMode::Contract(ContractMode::Legacy) => Err(crate::refusal::Error::contract(
            "contract operation version 1 is not supported; use contract_v2",
        )),
        ScanMode::Contract(ContractMode::Contract) => Ok(ScanResult::Contract(Box::new(
            crate::contract_operation::read(&identity, MAX_BYTES),
        ))),
        ScanMode::Contract(ContractMode::Edit) => {
            let (Some(expected), Some(edit)) = (&request.expected_revision, &request.edit) else {
                return Ok(ScanResult::Edit(Box::new(
                    crate::contract_edit::could_not_run(
                        "contract_edit needs expected_revision and edit",
                    ),
                )));
            };
            Ok(ScanResult::Edit(Box::new(crate::contract_edit::edit(
                &identity, MAX_BYTES, expected, edit,
            ))))
        }
        ScanMode::Run(mode) => measure(&request, &identity, mode, now)
            .map(|answer| ScanResult::Measured(Box::new(answer))),
    }
}

fn measure(
    request: &ScanRequest,
    identity: &Identity<'_>,
    mode: dual_run::RunMode,
    now: &impl Fn() -> Duration,
) -> Result<Answered, crate::refusal::Error> {
    let clock = request.timings.then_some(now);
    let started = clock.map(|now| now());
    let mut answered = match of_request(request, identity, mode, clock) {
        Ok(answered) => answered,
        Err(error) => {
            let stop = match error {
                crate::refusal::Error::Refused(refusal) => dual_run::RunStop::Refused {
                    reason: refusal.to_string(),
                    refusal_kind: refusal.kind.into(),
                },
                crate::refusal::Error::Request(reason) => dual_run::RunStop::Failed { reason },
            };
            Answered::stopped_scan(stop, mode, request.html)?
        }
    };
    if request.html && answered.html.is_none() {
        answered.html = Some(archkeel_report::page(&answered.frame));
    }
    answered.timings_asked = request.timings;
    answered.timings = answered.timings.map(|phases| Phases {
        wall: clock
            .zip(started)
            .map_or(Duration::ZERO, |(now, start)| now() - start),
        ..phases
    });
    Ok(answered)
}

fn of_request(
    request: &ScanRequest,
    identity: &Identity<'_>,
    mode: dual_run::RunMode,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    if let dual_run::RunMode::Discovery = mode {
        return discover(request, identity, clock);
    }
    match archkeel_collect::read_system(identity) {
        Ok(Some(_)) if request.part_of.is_some() => {
            let reason = "collect: unsupported: --part-of names the system of one part; this configuration is a system document";
            return refused(request, reason).map_err(Into::into);
        }
        Ok(Some(system)) => return system_run(request, identity, &system, clock),
        Ok(None) => {}
        Err(refusal) => return refused(request, &refusal.to_string()).map_err(Into::into),
    }
    one(request, identity, clock)
}

fn discover(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    if request.baseline.is_some() || request.write_baseline || request.part_of.is_some() {
        return refused(
            request,
            "Discovery does not read a baseline or a system contract",
        )
        .map_err(Into::into);
    }
    let prepared =
        archkeel_collect::LanguagePrepared::prepare(identity, None, clock, request.explorer)
            .map_err(|error| {
                let refusal = match error {
                    archkeel_collect::PrepareError::Input(refusal)
                    | archkeel_collect::PrepareError::Configuration { refusal, .. } => refusal,
                };
                crate::refusal::Error::Refused(refusal)
            })?;
    #[cfg(test)]
    COLLECTION_STARTS.with(|count| count.set(count.get() + 1));
    let scanned = prepared
        .collect(clock, request.explorer)
        .map_err(crate::refusal::Error::Refused)?;
    dual_run::discovered(&scanned, request.html).map_err(Into::into)
}

/// The frame of the scan of one configuration.
fn one(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    let part_of = match (&request.part_of, request.html) {
        (Some(asked), true) => match part_of(asked, identity) {
            Ok(found) => Some(found),
            Err(reason) => return refused(request, &reason).map_err(Into::into),
        },
        _ => None,
    };
    let part = scan_contracts::preflight(
        identity,
        MAX_BYTES,
        request.root_only,
        request.explorer,
        clock,
    )?;
    if let Ok(ready) = &part {
        ready
            .collector
            .check_inputs()
            .map_err(crate::refusal::Error::Refused)?;
    }
    collect_scan(request, part, part_of, None, clock)?
        .publish(clock, true)
        .map_err(Into::into)
}

fn collect_scan(
    request: &ScanRequest,
    preflight: Preflight,
    part_of: Option<dual_run::PartOf>,
    system_part: Option<&str>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<dual_run::EvaluatedScan, crate::refusal::Error> {
    let PreparedScan {
        collector,
        contracts,
    } = match preflight {
        Ok(ready) => ready,
        Err(error) => return Err(crate::refusal::Error::Refused(error)),
    };
    #[cfg(test)]
    COLLECTION_STARTS.with(|count| count.set(count.get() + 1));
    let scanned = collector.collect(clock, request.explorer);
    match scanned {
        Ok(scanned) => {
            let accept = baseline_input(&scanned, request.baseline.clone(), request.write_baseline);
            let (prepared, collected, validated) =
                (scanned.prepared, scanned.collected, scanned.validated);
            let mut evaluated = decide(
                scanned,
                contracts,
                request,
                accept,
                part_of,
                system_part,
                clock,
            )?;
            evaluated.timings.prepare += prepared;
            evaluated.timings.collect = collected;
            evaluated.timings.validate = validated;
            Ok(evaluated)
        }
        Err(refusal) => Err(crate::refusal::Error::Refused(refusal)),
    }
}

/// The run of a scan that `archkeel-collect` completed.
fn decide(
    scanned: Scanned,
    contracts: (Usable, u64),
    options: &ScanRequest,
    accept: Option<baseline_frame::Input>,
    part_of: Option<dual_run::PartOf>,
    system_part: Option<&str>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<dual_run::EvaluatedScan, crate::refusal::Error> {
    let reading = clock.map(|now| now());
    let (tree, inside_bytes) = contracts;
    // AD-466: the core reads and binds each provenance document of the tree.
    let documents = crate::provenance::read(&scanned, &tree, inside_bytes, MAX_BYTES)?;
    let read = clock
        .zip(reading)
        .map_or(Duration::ZERO, |(now, start)| now() - start);
    let (path, _) = scanned
        .contract
        .as_ref()
        .ok_or_else(|| crate::refusal::Error::contract("verification requires a contract"))?;
    let contract_files: std::collections::BTreeMap<_, _> =
        std::iter::once((path.clone(), tree.root.digest().as_text().to_owned()))
            .chain(
                tree.tree
                    .iter()
                    .flat_map(|tree| tree.mounts())
                    .map(|mount| (mount.path().clone(), mount.digest().as_text().to_owned())),
            )
            .chain(
                tree.node_files
                    .iter()
                    .filter(|(file, _)| file != path)
                    .cloned(),
            )
            .chain(documents.bound())
            .collect();
    let collector = scanned.collector();
    let file_sizes = scan_contracts::file_sizes(&scanned, &tree, MAX_BYTES);
    let scope_hold = scanned.test_scope_hold();
    let entry_points = options.explorer.then(|| scanned.entry_points()).flatten();
    let Scanned {
        roots,
        namespace,
        contract,
        request,
        reply,
        ..
    } = scanned;
    let (path, contract) = contract
        .ok_or_else(|| crate::refusal::Error::contract("verification requires a contract"))?;
    let target = reply.reply().facts.runtime.target_description.clone();
    let library_key = reply.reply().facts.validation.standard_library.clone();
    let mut evaluated = dual_run::evaluate(
        Run {
            case: "scan".to_owned(),
            path,
            contract,
            tree: RunTree::Prepared(Box::new(tree)),
            reply: ReplyInput::Collected(Box::new(Ok(reply))),
            sections: Vec::new(),
            namespace,
            roots,
            baseline: false,
            accept,
            report: false,
            html: options.html,
            part_of,
            fixed_runtime_load: Some(match system_part {
                Some(part) => FixedRuntimeLoadRule::SystemPart(part.to_owned()),
                None => FixedRuntimeLoadRule::Standalone,
            }),
            topology: options.topology,
            explorer: options.explorer,
            base: None::<fn(Option<&Ingested>, Shared) -> Option<String>>,
            trust: in_process(collector, file_sizes),
            collect: Some(crate::dual_run::Collect::Derived {
                request,
                contract_files,
                target,
            }),
            documents: Some(documents),
            scope_hold,
            entry_points,
            sdk_libraries: archkeel_store::sdk_libraries(&library_key)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        },
        clock,
    )?;
    evaluated.timings.prepare = read;
    Ok(evaluated)
}

fn refused(request: &ScanRequest, reason: &str) -> Result<Answered, String> {
    let ScanMode::Run(mode) = request.mode else {
        return Err(reason.to_owned());
    };
    Answered::stopped_scan(
        dual_run::RunStop::Refused {
            reason: reason.to_owned(),
            refusal_kind: dual_run::StopKind::Unsupported,
        },
        mode,
        request.html,
    )
}

#[cfg(test)]
thread_local! {
    static PART_RULE_EXECUTIONS: std::cell::RefCell<Vec<(String, std::collections::BTreeMap<String, usize>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn take_part_rule_executions() -> Vec<(String, std::collections::BTreeMap<String, usize>)>
{
    PART_RULE_EXECUTIONS.with(|rows| std::mem::take(&mut *rows.borrow_mut()))
}

fn system_run(
    request: &ScanRequest,
    identity: &Identity<'_>,
    system: &archkeel_collect::System,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    if request.baseline.is_some() || request.write_baseline {
        let reason = "collect: unsupported: a system run has no baseline";
        return refused(request, reason).map_err(Into::into);
    }
    let part_request = ScanRequest {
        html: false,
        part_of: None,
        topology: request.topology || request.html,
        ..request.clone()
    };
    let mut prepared = Vec::with_capacity(system.parts.len());
    for part in &system.parts {
        let part_identity = Identity {
            config: &part.config,
            ..*identity
        };
        let part_scan = scan_contracts::preflight(
            &part_identity,
            MAX_BYTES,
            request.root_only,
            request.explorer,
            clock,
        )?;
        match part_scan {
            Ok(ready) => prepared.push((&part.id, ready)),
            Err(error) => return refused(request, &error.to_string()).map_err(Into::into),
        }
    }
    for (_, part) in &prepared {
        if let Err(error) = part.collector.check_inputs() {
            return refused(request, &error.to_string()).map_err(Into::into);
        }
    }
    let mut scans = Vec::with_capacity(prepared.len());
    let (mut names_a_gap, mut timings) = (false, Phases::default());
    for (id, part) in prepared {
        #[cfg(test)]
        let before = archkeel_eval::rule_execution_counts();
        let scan = collect_scan(&part_request, Ok(part), None, Some(id), clock)?;
        #[cfg(test)]
        PART_RULE_EXECUTIONS.with(|rows| {
            let counts = archkeel_eval::rule_execution_counts()
                .into_iter()
                .filter_map(|(rule, count)| {
                    let delta = count - before.get(&rule).copied().unwrap_or(0);
                    (delta > 0).then_some((rule, delta))
                })
                .collect();
            rows.borrow_mut().push((id.to_owned(), counts));
        });
        names_a_gap |= scan.names_a_gap;
        timings = Phases::plus(timings, scan.timings);
        scans.push(scan);
    }
    let joining = clock.map(|now| now());
    let frame = dual_run::join_system(system, scans, request.html || request.topology)?;
    let html = request.html.then(|| archkeel_report::page(&frame));
    Ok(Answered {
        frame,
        html,
        names_a_gap,
        timings: Some(Phases {
            join: clock
                .zip(joining)
                .map_or(Duration::ZERO, |(now, start)| now() - start),
            ..timings
        }),
        timings_asked: false,
    })
}

/// The derived request of a frame, for the tests.
#[cfg(test)]
pub(crate) fn derived(frame: &Value) -> Option<&Value> {
    frame.get("self_test")?.get("collect")?.get("request")
}

#[cfg(test)]
#[path = "scan_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "contract_edit_tests.rs"]
mod contract_edit_tests;
#[cfg(test)]
#[path = "contract_operation_tests.rs"]
mod contract_operation_tests;
#[cfg(test)]
#[path = "contract_operation_v6_tests.rs"]
mod contract_operation_v6_tests;
#[cfg(test)]
#[path = "scan_v6_tests.rs"]
mod scan_v6_tests;

#[cfg(test)]
#[path = "scan_symbol_preflight_tests.rs"]
mod symbol_preflight_tests;
#[cfg(test)]
#[path = "scan_work_tests.rs"]
mod work_tests;

#[cfg(test)]
#[path = "scan_paired_tests.rs"]
mod paired_tests;
