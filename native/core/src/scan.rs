// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan request of the shell: the core selects and runs the collector (AD-406, AD-881).
//!
//! The shell sends the repository and config paths with the Git state. The request cannot
//! supply collector facts or trust. After collection, the core reads the inside contracts
//! in rounds (AD-379) and sends the typed reply to `dual_run::run`.
//!
//! `Producer::Trusted` requires a collector run with verified provenance. If the core cannot
//! run a collector, the frame gives the reason and the shell gives UNKNOWN without a fallback.

use std::time::Duration;

use serde::Deserialize;
#[cfg(test)]
use serde_json::Value;

use archkeel_collect::{Identity, Over, Refusal, RefusalKind, Scanned};
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};
use archkeel_store::Ingested;

use crate::baseline_frame;
use crate::contract::{ContractInput, ContractState};
use crate::dual_run::{self, Answered, Phases, ReplyInput, Run, Shared, Trust, CODE_DIGEST};
use crate::scan_contracts;

/// The first words of the reason of a reply that the core cannot verify. The shell counts it.
pub(crate) const PRODUCER_NOT_VERIFIED: &str = "producer not verified";
/// The protocol of the scan request.
const PROTOCOL: &str = "archkeel-core-scan-1";
/// The byte bound for scan inputs.
const MAX_BYTES: u64 = 64 << 20;
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanRequest {
    #[serde(rename = "protocol")]
    _protocol: String,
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
    let mut answered = of_request(&request, clock)?;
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
            return dual_run::refused_scan(reason, request.html).map_err(Into::into);
        }
        Ok(Some(system)) => return system_run(request, &identity, &system, clock),
        Ok(None) => {}
        Err(refusal) => return refused(&refusal, request.html).map_err(Into::into),
    }
    one(request, &identity, None, clock)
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
        return dual_run::refused_scan(reason, request.html).map_err(Into::into);
    }
    // Each part gives its topology to the page of the system; the page is one for all parts.
    let part_request = ScanRequest {
        html: false,
        part_of: None,
        topology: request.topology || request.html,
        ..request.clone()
    };
    // A part that the core refused has no timings, so the system has none: never a partial sum.
    let (mut frames, mut names_a_gap, mut timings) = (Vec::new(), false, Some(Phases::default()));
    for part in &system.parts {
        let part_identity = Identity {
            config: &part.config,
            ..*identity
        };
        let answered = one(&part_request, &part_identity, Some(&part.id), clock)?;
        names_a_gap |= answered.names_a_gap;
        timings = timings
            .zip(answered.timings)
            .map(|(sum, part)| Phases::plus(sum, part));
        frames.push(answered.frame);
    }
    let joining = clock.map(|now| now());
    let frame = crate::system::join(system, &frames, (request.html, request.topology))?;
    Ok(Answered {
        frame,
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
    system_part: Option<&str>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    let part_of = match (&request.part_of, request.html) {
        (Some(asked), true) => match part_of(asked, identity) {
            Ok(found) => Some(found),
            Err(reason) => {
                return dual_run::refused_scan(&reason, request.html).map_err(Into::into)
            }
        },
        _ => None,
    };
    let prepared =
        match archkeel_collect::Prepared::prepare(identity, MAX_BYTES, clock, request.explorer) {
            Ok(prepared) => prepared,
            Err(refusal) if refusal.kind == RefusalKind::ParseWork => {
                return Err(crate::refusal::Error::Refused(refusal));
            }
            Err(refusal) => return refused(&refusal, request.html).map_err(Into::into),
        };
    let (insides, contract) = scan_contracts::prepared_tree(&prepared, MAX_BYTES)?;
    if let Some(reason) = contract.as_ref().and_then(|contract| {
        crate::capability::Capability::refusal_for(
            Some(prepared.language),
            !prepared.rust_facts_configured,
            contract,
        )
    }) {
        return Err(crate::refusal::Error::Refused(Refusal {
            part: "contract",
            reason,
            kind: RefusalKind::Unsupported,
        }));
    }
    let scanned = prepared.collect(clock, request.explorer);
    match scanned {
        Ok(scanned) => {
            if request.root_only {
                let input = ContractInput {
                    path: scanned.contract.0.clone(),
                    bytes: scanned.contract.1.clone(),
                    insides: Vec::new(),
                };
                if let ContractState::Missing(paths) = crate::contract::answer(input).0 {
                    return dual_run::refused_scan(
                        &format!(
                            "collect: unsupported: inside contracts: {}",
                            paths.join(", ")
                        ),
                        request.html,
                    )
                    .map_err(Into::into);
                }
            }
            let accept = baseline_input(&scanned, request.baseline.clone(), request.write_baseline);
            let (prepared, collected, validated) =
                (scanned.prepared, scanned.collected, scanned.validated);
            let answered = decide(
                scanned,
                (insides, contract),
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
        Err(refusal) => refused(&refusal, request.html).map_err(Into::into),
    }
}

/// The run of a scan that `archkeel-collect` completed.
fn decide(
    scanned: Scanned,
    contracts: (
        Vec<crate::contract::InsideFile>,
        Option<crate::contract::Usable>,
    ),
    options: &ScanRequest,
    accept: Option<baseline_frame::Input>,
    part_of: Option<dual_run::PartOf>,
    system_part: Option<&str>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, String> {
    let reading = clock.map(|now| now());
    let (insides, tree) = contracts;
    // AD-466: the core reads and binds each provenance document of the tree.
    let documents = crate::provenance::read(&scanned, &insides, MAX_BYTES)?;
    let read = clock
        .zip(reading)
        .map_or(Duration::ZERO, |(now, start)| now() - start);
    let contract_files: std::collections::BTreeMap<_, _> = std::iter::once((
        scanned.contract.0.clone(),
        archkeel_facts::identity::sha256_hex(&scanned.contract.1),
    ))
    .chain(insides.iter().map(|file| {
        (
            file.reference.clone(),
            archkeel_facts::identity::sha256_hex(&file.bytes),
        )
    }))
    .chain(documents.bound())
    .collect();
    let collector = scanned.collector();
    let file_sizes = tree.as_ref().map_or_else(Default::default, |contract| {
        scan_contracts::file_sizes(&scanned, contract, MAX_BYTES)
    });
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
            insides,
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

/// The frame of a scan that `archkeel-collect` refused: no reply and no contract, and the
/// `collect` part names why. The frame decides nothing, so the shell gives UNKNOWN.
fn refused(refusal: &Refusal, html: bool) -> Result<Answered, String> {
    dual_run::refused_scan(&refusal.to_string(), html)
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
