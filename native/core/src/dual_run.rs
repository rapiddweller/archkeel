// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine command of the dual run (AD-360): one JSON request in, one engine frame out.
//!
//! A scan supplies its validated tree and reply. The harness supplies bytes. The engine frame
//! records the result and the contract rules and reply count that the harness can check.

use std::collections::BTreeMap;
use std::time::Duration;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
#[cfg(any(test, feature = "harness"))]
use archkeel_model::Producer;
use archkeel_store::Ingested;
#[cfg(any(test, feature = "harness"))]
use serde::Deserialize;

use crate::baseline_frame;
use crate::contract::{ContractInput, ContractState, RunTree};
#[cfg(any(test, feature = "harness"))]
use crate::decode::{decode, hex, insides, InsideJson, ReplyBytes, INFLATE_LIMIT};
use crate::engine::{Answer, Engine};
use crate::ingest::ReplyState;
use crate::request::{self, Request};
use archkeel_model::{Reason, Settings, Unsupported};
use archkeel_report::Named;
#[path = "collection_frame.rs"]
mod collection_frame;
#[path = "frame_parts.rs"]
mod frame_parts;
pub(crate) use collection_frame::discovered;
#[cfg(test)]
pub(crate) use collection_frame::{Discovered, ScopedCoverage};
#[cfg(test)]
pub(crate) use frame_parts::{typed_rows, Parts as FrameParts, StoppedScan, COMPLETED};
pub(crate) use frame_parts::{
    Answered, Collect, InterfaceProvenance, InterfaceRow, PartOf, PartRow, Phases, RunMode,
    RunStop, StopKind, SystemFrame, CODE_DIGEST,
};
use frame_parts::{ContractCheck, Parts, ReplyCheck, SelfTest, UnsupportedParts, ENGINE};
#[path = "evaluated_scan.rs"]
mod evaluated_scan;
#[cfg(any(test, feature = "harness"))]
pub(crate) use evaluated_scan::run;
pub(crate) use evaluated_scan::EvaluatedScan;
#[path = "system.rs"]
mod system;
pub(crate) use system::join as join_system;

/// Version 2 adds the settings of the shell: `namespace` and `standard_library` (AD-372).
/// Version 3 adds `insides`: the inside contracts that the shell read (AD-379).
/// Version 4 adds `roots`: the scan roots of the configuration (AD-384).
/// Version 5 removes `pinned`: the core takes no trust statement from a request (AD-388).
#[cfg(any(test, feature = "harness"))]
const PROTOCOL: &str = "archkeel-dual-run-5";
/// The longest `collector_argv` that a test request can name (AD-378 point 4: the producer of the
/// dual-run request is the word of a test caller, not evidence).
#[cfg(any(test, feature = "harness"))]
const ARGV_LIMIT: usize = 64;
#[cfg(any(test, feature = "harness"))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DualRunRequest {
    // Checked before through `Head`.
    #[serde(rename = "protocol")]
    _protocol: String,
    case: String,
    // The shell fields: the core reads no file, so it uses only the bytes below.
    #[serde(rename = "root")]
    _root: String,
    #[serde(rename = "config")]
    _config: String,
    /// A baseline changes what a run reports: `Run::baseline`.
    baseline: Option<String>,
    /// The command of an external collector; `None` for the bundled collector. The core cannot
    /// verify a pin of an external collector, so it never trusts one (AD-388). A request with a
    /// `pinned` field is refused as an unknown field.
    collector_argv: Option<Vec<String>>,
    contracts: BTreeMap<String, String>,
    reply: Option<ReplyBytes>,
    sections: Vec<String>,
    /// The namespace of the configuration, which the shell reads (AD-372).
    namespace: String,
    /// The profile of the reply as the shell read it, and its standard library (AD-372).
    profile: String,
    standard_library: Vec<String>,
    /// The inside contracts that the shell read for the paths of an earlier frame (AD-379).
    insides: Vec<InsideJson>,
    /// The scan roots of the configuration, which the shell reads (AD-384). The model binds
    /// them to the scope of the reply, so they are not the word of the caller.
    roots: Vec<String>,
}

/// The frame of one request. An error is a request that the core cannot read.
#[cfg(any(test, feature = "harness"))]
pub(crate) fn answer(input: &[u8]) -> Result<Answered, String> {
    let request: DualRunRequest = decode(input, PROTOCOL)?;
    bounded(&request)?;
    let [(path, contract)] =
        <[(String, String); 1]>::try_from(request.contracts.into_iter().collect::<Vec<_>>())
            .map_err(|found| {
                let count = found.len();
                format!(
                    "{}: one root contract expected, {count} found",
                    request.case
                )
            })?;
    let producer = producer(request.collector_argv.as_ref());
    let (profile, standard_library) = (request.profile, request.standard_library);
    run(
        Run {
            topology: false,
            explorer: false,
            case: request.case,
            path,
            contract: contract.into_bytes(),
            tree: RunTree::Supplied(insides(request.insides)?),
            reply: ReplyInput::bytes(request.reply.map(|bytes| hex(&bytes.hex)).transpose()?),
            sections: request::sections(&request.sections)?,
            namespace: request.namespace,
            roots: request.roots,
            baseline: request.baseline.is_some(),
            accept: None,
            report: true,
            html: false,
            part_of: None,
            fixed_runtime_load: None,
            base: None::<fn(Option<&Ingested>, Shared) -> Option<String>>,
            trust: move |namespace, _: Option<&Ingested>| Trust {
                settings: Settings::new(namespace, profile, standard_library)
                    .with_producer(producer),
                gap: None,
            },
            collect: None,
            documents: None,
            sdk_libraries: Vec::new(),
            scope_hold: None,
            entry_points: None,
            part_id: None,
            others: Vec::new(),
        },
        None::<&fn() -> Duration>,
    )
}

/// The reply of a run: none, the bytes of a request, or the reply of the collector that the core
/// ran in its own process (AD-406). Only the scan request makes the last one.
pub(crate) enum ReplyInput {
    #[cfg(any(test, feature = "harness"))]
    Absent,
    #[cfg(any(test, feature = "harness"))]
    Bytes(Vec<u8>),
    Collected(Box<Result<Ingested, String>>),
}

impl ReplyInput {
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn bytes(reply: Option<Vec<u8>>) -> ReplyInput {
        reply.map_or(ReplyInput::Absent, ReplyInput::Bytes)
    }
}

/// A further part of a system run (D1): its id, the reply of its collector, the settings that its trust decided and
/// what its frame rows need. The primary part is the `Run` itself.
pub(crate) struct ExtraPart {
    pub(crate) id: String,
    pub(crate) namespace: String,
    pub(crate) reply: Ingested,
    pub(crate) trust: Trust,
    pub(crate) roots: Vec<String>,
    pub(crate) snapshot: archkeel_facts::request::Snapshot,
    pub(crate) entry_points: Option<archkeel_facts::data::entry_points::EntryPoints>,
    /// The request that the core derived for this part and the digest of its contract files.
    pub(crate) collect: Collect,
}

/// What a request kind gives to the one engine path (`run`): the dual run of the harness
/// (`answer`) or the check request of the shell (`check.rs`). The two kinds differ only here.
pub(crate) struct Run<B, T> {
    pub(crate) explorer: bool,
    pub(crate) topology: bool,
    pub(crate) case: String,
    pub(crate) path: String,
    pub(crate) contract: Vec<u8>,
    pub(crate) tree: RunTree,
    pub(crate) reply: ReplyInput,
    pub(crate) sections: Vec<archkeel_report::Section>,
    pub(crate) namespace: String,
    pub(crate) roots: Vec<String>,
    /// A baseline of the dual-run harness is refused by name; the scan request uses `accept`.
    pub(crate) baseline: bool,
    /// The baseline of a scan request: the checked file and whether to write one (AD-546).
    pub(crate) accept: Option<crate::baseline_frame::Input>,
    /// True when the frame names the report payload part (the dual run).
    pub(crate) report: bool,
    /// Request a static presentation of the same ruling in the frame.
    pub(crate) html: bool,
    /// The system that the page of a scan request is a part of (E4); `None` for the others.
    pub(crate) part_of: Option<PartOf>,
    /// The reserved id of the mandatory rule in this linked scan.
    pub(crate) fixed_runtime_load: Option<FixedRuntimeLoadRule>,
    /// The reading of the base reply of a check request (AD-399); the dual run has none.
    pub(crate) base: Option<B>,
    /// The settings for the validated reply and the reason it cannot supply evidence, if any.
    pub(crate) trust: T,
    /// The `collect` part of the self-test of a scan request (AD-406); `None` for the others.
    pub(crate) collect: Option<Collect>,
    /// The provenance documents that a scan request read (AD-466); `None` for the others.
    pub(crate) documents: Option<crate::provenance::Documents>,
    /// The SDK libraries of the profile that a contract can forbid by name (`reference.namespace`).
    pub(crate) sdk_libraries: Vec<String>,
    /// The coverage gap of a scan that left test files out by default (AD-1119).
    pub(crate) scope_hold: Option<String>,
    /// The entry points of an Explorer scan, or none when its language has no reader (#2040).
    pub(crate) entry_points: Option<archkeel_facts::data::entry_points::EntryPoints>,
    /// The id of the primary part and the further parts of a system run: the model joins them and every row of the
    /// frame names its part. Empty for a single scan, whose frame carries no `part`.
    pub(crate) part_id: Option<String>,
    pub(crate) others: Vec<ExtraPart>,
}

/// The inputs of the candidate that the base shares: the namespace, the contract and the roots.
// Only the check request of a test build reads the base (`base.rs`).
#[cfg_attr(not(any(test, feature = "harness")), expect(dead_code))]
pub(crate) struct Shared {
    pub(crate) namespace: String,
    pub(crate) input: ContractInput,
    pub(crate) roots: Vec<String>,
}

/// The settings for the reply and the reason it cannot supply evidence, if any.
pub(crate) struct Trust {
    pub(crate) settings: Settings,
    pub(crate) gap: Option<String>,
}

/// What the further parts of a system run leave for the frame: the id and snapshot of each, the first reason that a
/// part cannot supply evidence, and the `collect` part of each part's self-test.
#[derive(Default)]
struct Joined {
    ids: Vec<(String, archkeel_facts::request::Snapshot)>,
    gap: Option<String>,
    collects: Vec<frame_parts::PartCollect>,
    namespaces: Vec<String>,
}

/// The frame rows that the parts of a system add to: one set of rows, each row naming its part.
struct Rows<'a> {
    explorer: &'a mut Vec<archkeel_report::ExplorerPart>,
    locations: &'a mut BTreeMap<String, frame_parts::Location>,
    gaps: &'a mut Vec<frame_parts::CollectionGap>,
}

/// Join the further parts of a system run into the engine, add their rows tagged by part, and return the id and
/// snapshot of each part and the first reason that a part cannot supply evidence.
fn join_parts(
    engine: &mut Engine,
    others: Vec<ExtraPart>,
    rows: &mut Rows<'_>,
    (input, explorer, door_rules): (&ContractInput, bool, bool),
) -> Result<Joined, String> {
    let mut joined = Joined::default();
    for other in others {
        let settings =
            settings_of(other.trust.settings, input, other.roots).with_door_rules(door_rules);
        let enabled = explorer && other.trust.gap.is_none();
        let facts = (&other.reply.reply().facts, other.reply.linked());
        for mut row in archkeel_report::explorer_parts(Some(facts), enabled, other.entry_points) {
            row.set_part(other.id.clone());
            rows.explorer.push(row);
        }
        for (id, place) in
            collection_frame::locations(Some(&other.reply), &input.path, &input.bytes, &settings)
        {
            match rows.locations.get(&id) {
                None => {
                    rows.locations.insert(id, place);
                }
                Some(known) if *known == place => {}
                Some(_) => return Err(format!("system: the evidence {id} names two places")),
            }
        }
        let (mut gaps, _) = frame_parts::collection_metadata(Some(&other.reply));
        for row in &mut gaps {
            row.part = Some(other.id.clone());
        }
        rows.gaps.append(&mut gaps);
        joined.namespaces.push(other.namespace);
        let named = other
            .trust
            .gap
            .map(|gap| format!("part {}: {gap}", other.id));
        joined.gap = joined.gap.take().or(named);
        joined.collects.push(frame_parts::PartCollect {
            part: other.id.clone(),
            collect: other.collect,
        });
        joined.ids.push((other.id, other.snapshot));
        engine.add_part(other.reply, settings);
    }
    Ok(joined)
}

#[expect(
    clippy::too_many_lines,
    reason = "the engine path of one request is one ordered sequence (AD-1090 adds two lines)"
)]
pub(crate) fn evaluate(
    run: Run<
        impl FnOnce(Option<&Ingested>, Shared) -> Option<String>,
        impl FnOnce(String, Option<&Ingested>) -> Trust,
    >,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<EvaluatedScan, String> {
    let evaluating = clock.map(|now| now());
    let system_part = match &run.fixed_runtime_load {
        Some(FixedRuntimeLoadRule::SystemPart(id)) => Some(id.clone()),
        _ => None,
    };
    let mut engine = Engine::default();
    let reply = ingest(&mut engine, run.reply);
    let input = ContractInput {
        path: run.path,
        bytes: run.contract,
        #[cfg(any(test, feature = "harness"))]
        insides: Vec::new(),
    };
    let (contract, input) = match run.tree {
        RunTree::Prepared(usable) => (engine.install_contract(*usable), input),
        #[cfg(any(test, feature = "harness"))]
        RunTree::Supplied(insides) => {
            let input = ContractInput { insides, ..input };
            (engine.take_contract(&input), input)
        }
    };
    // Both commits in a harness check use the baseline contract (AD-399).
    let base = run.base.and_then(|base| {
        let shared = Shared {
            namespace: run.namespace.clone(),
            input: input.clone(),
            roots: run.roots.clone(),
        };
        base(engine.reply(), shared)
    });
    let namespace = run.namespace.clone();
    let trust = (run.trust)(run.namespace, engine.reply());
    let explorer_enabled = run.explorer && trust.gap.is_none();
    let tag = run.part_id.clone();
    let mut explorer = archkeel_report::explorer_parts(
        engine
            .reply()
            .map(|reply| (&reply.reply().facts, reply.linked())),
        explorer_enabled,
        run.entry_points,
    );
    for row in &mut explorer {
        if let Some(id) = &tag {
            row.set_part(id.clone());
        }
    }
    let settings = settings_of(trust.settings, &input, run.roots)
        .with_door_rules(run.fixed_runtime_load.is_some());
    let file_sizes = settings.file_sizes().clone();
    let mut locations =
        collection_frame::locations(engine.reply(), &input.path, &input.bytes, &settings);
    let (mut collection_gaps, mut measures) = frame_parts::collection_metadata(engine.reply());
    for gap in &mut collection_gaps {
        gap.part = tag.clone();
    }
    let mut rows = Rows {
        explorer: &mut explorer,
        locations: &mut locations,
        gaps: &mut collection_gaps,
    };
    let joined = join_parts(
        &mut engine,
        run.others,
        &mut rows,
        (&input, run.explorer, run.fixed_runtime_load.is_some()),
    )?;
    // The measures of one part do not state the system: they are not measured.
    if !joined.ids.is_empty() {
        measures = None;
    }
    let contract_digest = archkeel_facts::identity::sha256_hex(&input.bytes);
    engine.hold_unverified_reply(trust.gap.or(joined.gap.clone()));
    engine.answer(Request::Settings(settings.clone()));
    let path = input.path;
    // A budget that the baseline compares within its ceiling is decided by the comparison, so the
    // profile does not hold the run for it. The values come from a first derivation (#2162).
    let _ = engine.inputs();
    let derived = engine.graph().zip(engine.reply());
    let compared = baseline_frame::compared_budgets(
        run.accept.as_ref(),
        (
            derived.map(|(graph, _)| graph),
            derived.map(|(_, reply)| reply),
            measures.as_ref(),
        ),
    );
    if !compared.is_empty() {
        engine.answer(Request::Settings(settings.with_compared_budgets(compared)));
    }
    let report = frame_parts::report_check(&mut engine, run.report);
    // AD-466: a request without documents names the hygiene that it cannot check.
    // The namespaces of every part: a reference of any part is inside a system.
    let namespaces: Vec<String> = std::iter::once(namespace.clone())
        .chain(joined.namespaces.iter().cloned())
        .collect();
    let hygiene = frame_parts::hygiene_of(
        &mut engine,
        (run.documents.as_ref(), &run.sdk_libraries),
        &namespaces,
        &path,
        run.accept
            .as_ref()
            .is_some_and(baseline_frame::holds_budgets),
    );
    let mut named = named(&contract, run.baseline, &engine, &path);
    if matches!(contract, ContractState::Parsed(_)) {
        named.fixed_runtime_load = run.fixed_runtime_load;
    }
    let fixed_runtime_load_id = named
        .fixed_runtime_load
        .as_ref()
        .map(FixedRuntimeLoadRule::id);
    let holds = crate::rules::Holds {
        base,
        allowance_paths: hygiene.allowance_paths,
        excluded_tests: run
            .scope_hold
            .map(|why| (run.part_of.as_ref().map(|part| part.part.clone()), why)),
    };
    named.rules.extend(hygiene.rules);
    named.notes.extend(hygiene.notes);
    let crate::rules::Ruled {
        ruling,
        links,
        sections,
    } = engine
        .rule(named, holds, run.topology, &run.sections)
        .map_err(|problem| format!("{}: an inconsistent frame: {problem}", run.case))?;
    let topology = run.topology.then(|| {
        let facts = engine.reply().map(|reply| &reply.reply().facts);
        archkeel_report::project_topology(
            engine.models(),
            facts,
            ruling.scope(),
            &links,
            explorer_enabled,
        )
    });
    let explain = Some(engine.explain(&ruling));
    let (rows, sections) = archkeel_report::split_sections(sections);
    let refused = frame_parts::refusals(&reply, &contract, &sections, report.as_ref().err());
    let baseline = run.accept.map(|input| {
        let counts = (hygiene.budgets.as_slice(), measures.as_ref());
        let seen =
            baseline_frame::observed(&ruling, engine.reply(), engine.graph(), refused, counts);
        baseline_frame::build(input, &seen)
    });
    let names_a_gap = report.is_err()
        || !ruling.unsupported().is_empty()
        || !sections.is_empty()
        || !matches!(reply, ReplyCheck::Files(_))
        || !matches!(contract, ContractState::Parsed(_));
    let parts = Parts {
        explorer,
        measures,
        measures_state: (!joined.ids.is_empty()).then_some("NOT_MEASURED"),
        file_sizes,
        topology,
        explain,
        rule_rationales: engine
            .usable()
            .map_or_else(BTreeMap::new, |contract| contract.rationales())
            .into_iter()
            .chain(fixed_runtime_load_id.map(|id| {
                (
                    id,
                    "A plain import makes the dependency explicit.".to_owned(),
                )
            }))
            .collect(),
        contract_digest,
        collection_gaps,
        gaps: crate::baseline_frame::gap_rows(&ruling),
        baseline,
        system: None,
        part_of: run.part_of,
        engine: ENGINE,
        sections: frame_parts::typed_rows(rows)?,
        unsupported: UnsupportedParts {
            rules: None,
            parts: BTreeMap::new(),
            sections,
            report: report.err(),
        },
        self_test: SelfTest {
            contract: ContractCheck::of(contract),
            reply,
            collect: run.collect,
            parts: joined.collects,
        },
        locations,
    };
    let mut verification = collection_frame::Verification::of(
        &ruling,
        engine.reply(),
        &parts.self_test.collect,
        tag.as_deref().or(system_part.as_deref()),
    );
    for ((id, snapshot), (reply, _)) in joined.ids.iter().zip(engine.others()) {
        let mut coverage = collection_frame::ScopedCoverage::of(reply, snapshot, Some(id));
        coverage.observe_records(reply, ruling.cited_facts());
        verification.coverage.push(coverage);
    }
    let rendering = clock.map(|now| now());
    Ok(EvaluatedScan {
        ruling,
        parts,
        verification,
        system_names: system_part.map(|_| evaluated_scan::SystemNames::of(&engine)),
        case: run.case,
        html: run.html,
        names_a_gap,
        timings: Phases::evaluation(evaluating, rendering, rendering),
    })
}

/// The settings of a run: the trusted settings, bound to the root contract and to the scan roots.
/// No roots narrow the run: a receipt that needs them names `Part::ScanRoots`.
pub(crate) fn settings_of(
    settings: Settings,
    input: &ContractInput,
    roots: Vec<String>,
) -> Settings {
    let settings = settings.with_contract_source(&input.path, &input.bytes);
    if roots.is_empty() {
        settings
    } else {
        settings.with_roots(roots)
    }
}

/// The request refused by name when its `collector_argv` is longer than the limit.
#[cfg(any(test, feature = "harness"))]
fn bounded(request: &DualRunRequest) -> Result<(), String> {
    match &request.collector_argv {
        Some(argv) if argv.len() > ARGV_LIMIT => Err(format!(
            "{}: collector_argv has more than {ARGV_LIMIT} entries",
            request.case
        )),
        _ => Ok(()),
    }
}

/// The producer of the reply: only the bundled collector, which the shell runs itself. The core
/// cannot verify the pin of an external collector from anything that the caller cannot write, so
/// an external collector is never trusted, pinned or not (AD-388, L-35c). The model also needs
/// the reply to name the collector of its own profile (`Settings::bound`).
#[cfg(any(test, feature = "harness"))]
fn producer(collector_argv: Option<&Vec<String>>) -> Producer {
    if collector_argv.is_none() {
        Producer::Trusted
    } else {
        Producer::External
    }
}

/// The gaps of the request: a baseline or a contract that the core cannot use names the whole
/// contract, and a UML target has its UNKNOWN row (AD-470). A refused or absent reply gives no
/// model, so the report writes no PASS. The report adds the gaps of the model and writes the
/// status (AD-388).
fn named(contract: &ContractState, baseline: bool, engine: &Engine, path: &str) -> Named {
    let whole = match contract {
        _ if baseline => Some((
            archkeel_facts::reason::GapKind::Baseline,
            Reason::Unsupported(Unsupported::Baseline).to_string(),
        )),
        ContractState::Parsed(_) => None,
        ContractState::Missing(paths) => Some((
            archkeel_facts::reason::GapKind::InsideContractMissing,
            crate::contract::missing_reason(paths),
        )),
        ContractState::Refused(message) | ContractState::Retired(message) => Some((
            archkeel_facts::reason::GapKind::ContractRefused,
            format!("refused: {message}"),
        )),
    };
    Named {
        contract_kind: whole.as_ref().map(|(kind, _)| *kind),
        contract: whole.map(|(_, text)| text),
        uml: crate::contract::uml_row(engine.usable(), path),
        ..Named::default()
    }
}

/// What the engine knows of the reply of the request, after it ingests the reply.
fn ingest(engine: &mut Engine, reply: ReplyInput) -> ReplyCheck {
    let request = match reply {
        #[cfg(any(test, feature = "harness"))]
        ReplyInput::Absent => {
            return ReplyCheck::Absent("the request carries no collector reply".to_owned());
        }
        #[cfg(any(test, feature = "harness"))]
        ReplyInput::Bytes(bytes) => Request::Ingest {
            reply: bytes,
            inflate_limit: INFLATE_LIMIT,
        },
        ReplyInput::Collected(collected) => Request::Collected(request::Collected(collected)),
    };
    match engine.answer(request) {
        Answer::Reply(ReplyState::Ingested(files)) => ReplyCheck::Files(files),
        Answer::Reply(ReplyState::Refused(message)) => ReplyCheck::Refused(message),
        other => ReplyCheck::Refused(format!("unexpected answer {other:?}")),
    }
}

#[cfg(test)]
#[path = "dual_run_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tree_tests;

#[cfg(test)]
#[path = "hostile_tests.rs"]
mod hostile_tests;
