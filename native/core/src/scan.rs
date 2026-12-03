// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan request of the shell: the core selects and runs the collector (AD-406, AD-881).
//!
//! The shell sends the repository and config paths with the Git state. The request cannot
//! supply collector facts or trust. The core validates the contract tree before collection
//! and sends the typed reply to `dual_run::run`.
//!
//! `Producer::Trusted` requires a collector run with verified provenance. If the core cannot
//! run a collector, the frame gives the reason and carries no verdict.

use std::time::Duration;

use serde::Deserialize;
#[cfg(test)]
use serde_json::Value;

use archkeel_collect::{Identity, Over, RefusalKind, Scanned};
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::{declared_premise_id, PremiseName};
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};
use archkeel_store::Ingested;

use crate::baseline_frame;
use crate::contract::{RunTree, Usable};
use crate::dual_run::{self, Answered, Phases, ReplyInput, Run, Shared, Trust, CODE_DIGEST};
use crate::scan_contracts::{self, Preflight, PreparedScan};

/// The first words of the reason of a reply that the core cannot verify. The shell counts it.
pub(crate) const PRODUCER_NOT_VERIFIED: &str = "producer not verified";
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
    mode: dual_run::RunMode,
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
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartOfRequest {
    /// The repository path of the system document.
    document: String,
    /// The link from the page of the part to the page of the system, as the publisher writes it.
    #[serde(default)]
    href: Option<String>,
}
/// The frame of one scan request. An error is a request that the core cannot read.
pub(crate) fn answer(
    input: &[u8],
    now: &impl Fn() -> Duration,
) -> Result<Answered, crate::refusal::Error> {
    let request: ScanRequest = crate::decode::decode(input, PROTOCOL)?;
    let clock = request.timings.then_some(now);
    let started = clock.map(|now| now());
    let mut answered = match of_request(&request, clock) {
        Ok(answered) => answered,
        Err(error) => {
            let stop = match error {
                crate::refusal::Error::Refused(refusal) => {
                    dual_run::RunStop::Refused(refusal.to_string())
                }
                crate::refusal::Error::Request(reason) => dual_run::RunStop::Failed(reason),
            };
            Answered::stopped_scan(stop, request.mode, request.html)?
        }
    };
    if matches!(answered.outcome, dual_run::RunOutcome::Completed(_)) {
        answered.bind_verification(request.mode);
    } else if request.html && answered.html.is_none() {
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
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    let identity = Identity {
        root: &request.root,
        config: &request.config,
        discover_root: request.discover_root,
        git_head: request.git_head.as_deref(),
        dirty: request.dirty,
    };
    match archkeel_collect::read_system(&identity) {
        Ok(Some(_)) if request.part_of.is_some() => {
            let reason = "collect: unsupported: --part-of names the system of one part; this configuration is a system document";
            return refused(request, reason).map_err(Into::into);
        }
        Ok(Some(system)) => return system_run(request, &identity, &system, clock),
        Ok(None) => {}
        Err(refusal) => return refused(request, &refusal.to_string()).map_err(Into::into),
    }
    one(request, &identity, clock)
}

/// The run of a system document (AD-616): one scan for each part, joined into one frame. A part
/// is a scan with the identity of the request and the configuration of the part. The page, the
/// topology and the baseline belong to one part, so a system run refuses them.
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
    // Each part gives its topology to the page of the system; the page is one for all parts.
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
    // A part that the core refused has no timings, so the system has none: never a partial sum.
    let (mut frames, mut verifications) = (Vec::new(), Vec::new());
    let (mut names_a_gap, mut timings) = (false, Some(Phases::default()));
    for (id, part) in prepared {
        let answered = collect_scan(&part_request, Ok(part), None, Some(id), clock)?;
        let dual_run::RunOutcome::Completed(verification) = answered.outcome else {
            return Ok(answered);
        };
        names_a_gap |= answered.names_a_gap;
        timings = timings
            .zip(answered.timings)
            .map(|(sum, part)| Phases::plus(sum, part));
        frames.push(answered.frame);
        verifications.push(verification);
    }
    let joining = clock.map(|now| now());
    let (frame, verification) = crate::system::join(
        system,
        &frames,
        &verifications,
        request.html || request.topology,
    )?;
    let html = request.html.then(|| archkeel_report::page(&frame));
    Ok(Answered {
        frame,
        outcome: dual_run::RunOutcome::Completed(verification),
        html,
        names_a_gap,
        timings: timings.map(|sum| Phases {
            join: clock
                .zip(joining)
                .map_or(Duration::ZERO, |(now, start)| now() - start),
            ..sum
        }),
        timings_asked: false,
    })
}

/// The titles of the system of this part, read from the system document of the request (E4).
fn part_of(asked: &PartOfRequest, identity: &Identity<'_>) -> Result<dual_run::PartOf, String> {
    let document = Identity {
        config: &asked.document,
        ..*identity
    };
    let refused = |why: &str| format!("collect: unsupported: --part-of {}: {why}", asked.document);
    let system = match archkeel_collect::read_system(&document) {
        Ok(Some(system)) => system,
        Ok(None) => {
            return Err(refused(
                "not a system document (a .json file of kind system)",
            ))
        }
        Err(refusal) => return Err(refused(&refusal.reason)),
    };
    let part = system
        .parts
        .iter()
        .find(|part| part.config == identity.config)
        .ok_or_else(|| {
            refused(&format!(
                "no part names the configuration {}; name the system document of this part",
                identity.config
            ))
        })?;
    Ok(dual_run::PartOf {
        system: system.title.clone(),
        part: part.title.clone(),
        href: asked.href.clone(),
    })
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
    collect_scan(request, part, part_of, None, clock)
}

fn collect_scan(
    request: &ScanRequest,
    preflight: Preflight,
    part_of: Option<dual_run::PartOf>,
    system_part: Option<&str>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    let PreparedScan {
        collector,
        contracts,
    } = match preflight {
        Ok(ready) => ready,
        Err(error) => return refused(request, &error.to_string()).map_err(Into::into),
    };
    #[cfg(test)]
    COLLECTION_STARTS.with(|count| count.set(count.get() + 1));
    let rust_type_reach_premise =
        declared_premise_id(&contracts.0.root, PremiseName::RustTypeReach).is_some();
    let scanned = collector
        .with_rust_type_reach_premise(rust_type_reach_premise)
        .collect(clock, request.explorer);
    match scanned {
        Ok(scanned) => {
            let accept = baseline_input(&scanned, request.baseline.clone(), request.write_baseline);
            let (prepared, collected, validated) =
                (scanned.prepared, scanned.collected, scanned.validated);
            let answered = decide(
                scanned,
                contracts,
                request,
                accept,
                part_of,
                system_part,
                clock,
            )?;
            Ok(Answered {
                timings: answered.timings.map(|phases| Phases {
                    prepare: phases.prepare + prepared,
                    collect: collected,
                    validate: validated,
                    ..phases
                }),
                ..answered
            })
        }
        Err(refusal) if refusal.kind == RefusalKind::ParseWork => {
            Err(crate::refusal::Error::Refused(refusal))
        }
        Err(error) => refused(request, &error.to_string()).map_err(Into::into),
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
) -> Result<Answered, String> {
    let reading = clock.map(|now| now());
    let (tree, inside_bytes) = contracts;
    // AD-466: the core reads and binds each provenance document of the tree.
    let documents = crate::provenance::read(&scanned, &tree, inside_bytes, MAX_BYTES)?;
    let read = clock
        .zip(reading)
        .map_or(Duration::ZERO, |(now, start)| now() - start);
    let contract_files: std::collections::BTreeMap<_, _> = std::iter::once((
        scanned.contract.0.clone(),
        tree.root.digest().as_text().to_owned(),
    ))
    .chain(
        tree.tree
            .iter()
            .flat_map(|tree| tree.mounts())
            .map(|mount| (mount.path().clone(), mount.digest().as_text().to_owned())),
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
        contract: (path, contract),
        request,
        reply,
        ..
    } = scanned;
    let target = reply.reply().facts.runtime.target_description.clone();
    let library_key = reply.reply().facts.validation.standard_library.clone();
    let answered = dual_run::run(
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
    Ok(Answered {
        timings: answered.timings.map(|phases| Phases {
            prepare: read,
            ..phases
        }),
        ..answered
    })
}

/// The baseline of the request: the file read through the safe reader of the inside contracts
/// (a regular file inside the repository, not a link), checked by the contract crate. A file that
/// is absent, too large or damaged is a reason, not a silent "nothing accepted" (AD-546).
fn baseline_input(
    scanned: &Scanned,
    path: Option<String>,
    write: bool,
) -> Option<baseline_frame::Input> {
    let read = path.map(|path| {
        let limit = u64::try_from(archkeel_contract::policy::MAX_BASELINE_BYTES).unwrap_or(0);
        let file = match scanned.read_inside(&path, limit) {
            Ok(Some((_, bytes))) => archkeel_contract::policy::parse_baseline(&bytes)
                .map_err(|error| format!("{path}: {error}")),
            Ok(None) => Err(format!(
                "{path}: not a regular file inside the repository, or not readable"
            )),
            Err(Over(_)) => Err(format!("{path}: more than {limit} bytes")),
        };
        (path, file)
    });
    match (read, write) {
        (None, false) => None,
        (None, true) => Some(baseline_frame::Input::Write),
        (Some((path, file)), false) => Some(baseline_frame::Input::Compare { path, file }),
        (Some((path, file)), true) => Some(baseline_frame::Input::CompareAndWrite { path, file }),
    }
}

fn refused(request: &ScanRequest, reason: &str) -> Result<Answered, String> {
    Answered::stopped_scan(
        dual_run::RunStop::Refused(reason.to_owned()),
        request.mode,
        request.html,
    )
}

/// The trust of the scan request: the reply comes from the collector that this process ran.
/// The reply must still name the collector of the profile that ran and the code digest of this
/// build; anything else names the whole contract.
fn in_process(
    collector: &'static str,
    file_sizes: FileSizeInventory,
) -> impl FnOnce(String, Option<&Ingested>) -> Trust {
    move |namespace, reply: Option<&Ingested>| {
        let Some(reply) = reply else {
            return Trust {
                settings: Settings::new(namespace, String::new(), Vec::new()),
                gap: None,
            };
        };
        let facts = &reply.reply().facts;
        let key = facts.validation.standard_library.clone();
        let Some(standard_library) = archkeel_store::standard_library_at(&key) else {
            let names = archkeel_store::standard_library_everywhere(&key)
                .into_iter()
                .map(str::to_owned)
                .collect();
            return Trust {
                settings: Settings::new(namespace, collector.to_owned(), names),
                gap: Some("the target has no standard library table".to_owned()),
            };
        };
        let standard_library = standard_library.into_iter().map(str::to_owned).collect();
        let settings = Settings::new(namespace, collector.to_owned(), standard_library);
        let adapter = &facts.adapter;
        if facts.profile.as_str() == collector
            && adapter.name == collector
            && library_family(&key) == adapter.name
            && adapter.code_digest == CODE_DIGEST
        {
            return Trust {
                settings: settings
                    .with_producer(Producer::Trusted)
                    .with_file_sizes(file_sizes),
                gap: None,
            };
        }
        Trust {
            settings,
            gap: Some(format!(
                "{PRODUCER_NOT_VERIFIED}: the core ran the collector for {} and its \
                 reply names the adapter {} with the code digest {}",
                collector, adapter.name, adapter.code_digest
            )),
        }
    }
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
#[path = "scan_work_tests.rs"]
mod work_tests;
