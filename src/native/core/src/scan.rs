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

#[cfg(test)]
use serde_json::Value;

use archkeel_collect::{Identity, PhaseClock};
#[cfg(test)]
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;

use crate::contract_result::ContractResult;
#[cfg(test)]
use crate::dual_run::CODE_DIGEST;
use crate::dual_run::{self, Answered, Phases};
use crate::scan_contracts::{self, Preflight, PreparedScan};

#[path = "scan_decision.rs"]
mod decision;
#[cfg(test)]
use decision::COLLECTION_STARTS;
use decision::{decide, ContractMode, ScanMode, ScanRequest, MAX_BYTES};

#[path = "scan_parts.rs"]
mod parts_part;
use parts_part::parts_run;

/// The first words of the reason of a reply that the core cannot verify. The shell counts it.
#[cfg(test)]
use crate::dual_run::PRODUCER_NOT_VERIFIED;
/// The protocol of the scan request.
const PROTOCOL: &str = "archkeel-core-scan-2";

pub(crate) enum ScanResult {
    // Both boxed: the two results differ in size by hundreds of bytes.
    Measured(Box<Answered>),
    Contract(Box<ContractResult>),
    Edit(Box<crate::contract_edit::EditResult>),
}

/// Read declared architecture or run collection as specified by the scan request.
pub(crate) fn operation(
    input: &[u8],
    phase_clock: &PhaseClock,
) -> Result<ScanResult, crate::refusal::Error> {
    let request: ScanRequest = crate::decode::decode(input, PROTOCOL)?;
    if request.code_index && !matches!(request.mode, ScanMode::Run(dual_run::RunMode::Discovery)) {
        return Err(crate::refusal::Error::Request(
            "code_index requires Discovery".to_owned(),
        ));
    }
    let identity = Identity {
        root: &request.root,
        config: request.config_path(),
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
        ScanMode::Run(mode) => measure(&request, &identity, mode, phase_clock)
            .map(|answer| ScanResult::Measured(Box::new(answer))),
    }
}

fn measure(
    request: &ScanRequest,
    identity: &Identity<'_>,
    mode: dual_run::RunMode,
    phase_clock: &PhaseClock,
) -> Result<Answered, crate::refusal::Error> {
    let clock = request.timings.then_some(phase_clock);
    let started = clock.map(PhaseClock::now);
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
            Answered::stopped_scan(stop, mode)?
        }
    };
    answered.timings_asked = request.timings;
    answered.timings = answered.timings.map(|phases| Phases {
        wall: PhaseClock::elapsed(clock, started),
        ..phases
    });
    Ok(answered)
}

fn of_request(
    request: &ScanRequest,
    identity: &Identity<'_>,
    mode: dual_run::RunMode,
    clock: Option<&PhaseClock>,
) -> Result<Answered, crate::refusal::Error> {
    if matches!(mode, dual_run::RunMode::Discovery) && !(request.system && request.code_index) {
        return discover(request, identity, clock);
    }
    if request.system {
        return parts_run(request, identity, clock);
    }
    one(request, identity, clock)
}

fn discover(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&PhaseClock>,
) -> Result<Answered, crate::refusal::Error> {
    let prepared = archkeel_collect::LanguagePrepared::prepare_discovery(
        identity,
        request.is_config_optional(),
        request.code_index,
        clock,
    )
    .map_err(|error| {
        let refusal = match error {
            archkeel_collect::PrepareError::Input(refusal)
            | archkeel_collect::PrepareError::Configuration { refusal, .. } => refusal,
        };
        crate::refusal::Error::Refused(refusal)
    })?;
    #[cfg(test)]
    COLLECTION_STARTS.with(|count| count.set(count.get() + 1));
    let mut scans = Vec::with_capacity(prepared.len());
    let mut owners = std::collections::BTreeMap::new();
    for (dir, part) in prepared {
        // Only a manifest actually covered by an earlier collector proves membership.
        if part.language == archkeel_facts::language::Language::Rust
            && owners.contains_key(&format!("{dir}/Cargo.toml"))
        {
            continue;
        }
        let scanned = part
            .collect(clock, request.explorer || request.code_index)
            .map_err(crate::refusal::Error::Refused)?;
        for path in &scanned.reply.facts().coverage.selected_files {
            if let Some(first) = owners.insert(path.clone(), dir.clone()) {
                return Err(crate::refusal::Error::Refused(archkeel_collect::Refusal {
                    part: "config",
                    kind: archkeel_collect::RefusalKind::Unsupported,
                    reason: format!("overlapping projects {first} and {dir} select {path}"),
                }));
            }
        }
        scans.push((dir, scanned));
    }
    dual_run::discovered(
        &scans,
        scans.len() > 1 || scans.first().is_some_and(|(dir, _)| dir != "."),
    )
    .map_err(Into::into)
}

/// The frame of the scan of one configuration.
fn one(
    request: &ScanRequest,
    identity: &Identity<'_>,
    clock: Option<&PhaseClock>,
) -> Result<Answered, crate::refusal::Error> {
    let preparing = clock.map(PhaseClock::now);
    // Pass no clock into `preflight_single` so this single span covers `LanguagePrepared::prepare`,
    // guarded tree assembly, capability checks, and `check_inputs` without double counting.
    let part = scan_contracts::preflight_single(
        identity,
        MAX_BYTES,
        request.is_config_optional(),
        request.explorer,
        None,
    )?;
    if let Ok(ready) = &part {
        ready
            .collector
            .check_inputs()
            .map_err(crate::refusal::Error::Refused)?;
    }
    let preflight_time = PhaseClock::elapsed(clock, preparing);
    let (mut evaluated, producer_prepared) = collect_scan(request, part, clock)?;
    evaluated.timings.prepare += preflight_time;
    evaluated.timings.prepare_repo = evaluated.timings.prepare.saturating_sub(producer_prepared);
    evaluated.timings.prepare_producer = producer_prepared;
    evaluated.publish(clock, true).map_err(Into::into)
}

fn collect_scan(
    request: &ScanRequest,
    preflight: Preflight,
    clock: Option<&PhaseClock>,
) -> Result<(dual_run::EvaluatedScan, Duration), crate::refusal::Error> {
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
            let (prepared, producer_prepared, collected, validated) = (
                scanned.prepared,
                scanned.producer_prepared,
                scanned.collected,
                scanned.validated,
            );
            let mut evaluated = decide(scanned, contracts, request, None, None, clock)?;
            evaluated.timings.prepare += prepared;
            evaluated.timings.collect = collected;
            evaluated.timings.validate = validated;
            Ok((evaluated, producer_prepared))
        }
        Err(refusal) => Err(crate::refusal::Error::Refused(refusal)),
    }
}

/// The derived request of a frame, for the tests.
#[cfg(test)]
pub(crate) fn derived(frame: &Value) -> Option<&Value> {
    frame.get("self_test")?.get("collect")?.get("request")
}

#[cfg(test)]
#[path = "scan_optional_config_tests.rs"]
mod optional_config_tests;
#[cfg(test)]
#[path = "scan_parts_language_tests.rs"]
mod parts_language_tests;
#[cfg(test)]
#[path = "scan_parts_mixed_tests.rs"]
mod parts_mixed_tests;
#[cfg(test)]
#[path = "scan_parts_tests.rs"]
mod parts_tests;
#[cfg(test)]
#[path = "scan_scope_root_child_tests.rs"]
mod scope_root_child_tests;
#[cfg(test)]
#[path = "scan_scope_soundness_tests.rs"]
mod scope_soundness_tests;
#[cfg(test)]
#[path = "scan_signature_tests.rs"]
mod signature_tests;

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
