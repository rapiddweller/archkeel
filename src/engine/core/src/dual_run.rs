// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine command of the dual run (AD-360): one JSON request in, one engine frame out.
//!
//! A scan supplies its validated tree and reply. The harness supplies bytes. The engine frame
//! records the result and the contract rules and reply count that the harness can check.

use std::collections::BTreeMap;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
#[cfg(any(test, feature = "harness"))]
use archkeel_model::{Producer, Settings};
use archkeel_runner::PhaseClock;
#[cfg(any(test, feature = "harness"))]
use serde::Deserialize;

use crate::contract::{ContractInput, ContractState, RunTree};
#[cfg(any(test, feature = "harness"))]
use crate::decode::{decode, hex, ReplyBytes, INFLATE_LIMIT};
use crate::engine::{Answer, Engine};
use crate::ingest::ReplyState;
use crate::request::{self, Request};
use crate::rules::CoreInputs;
#[path = "collection_frame.rs"]
mod collection_frame;
#[path = "frame_parts.rs"]
mod frame_parts;
pub(crate) use collection_frame::{discovered, Answered, Frame};
#[cfg(test)]
pub(crate) use collection_frame::{Discovered, ScopedCoverage, StoppedScan};
#[cfg(test)]
pub(crate) use frame_parts::{typed_rows, Parts as FrameParts, CODE_DIGEST, COMPLETED};
pub(crate) use frame_parts::{Collect, Phases, RunMode, RunStop, StopKind};
use frame_parts::{ContractCheck, Parts, ReplyCheck, SelfTest, UnsupportedParts, ENGINE};
#[cfg(any(test, feature = "harness"))]
#[path = "base.rs"]
mod base;
#[path = "evaluated_scan.rs"]
mod evaluated_scan;
#[path = "dual_run_join.rs"]
mod join;
#[path = "scan_trust.rs"]
mod scan_trust;
#[path = "dual_run_types.rs"]
mod types;
#[cfg(any(test, feature = "harness"))]
pub(crate) use evaluated_scan::run;
pub(crate) use evaluated_scan::EvaluatedScan;
use join::{join_parts, Rows};
pub(crate) use scan_trust::linked_trust;
#[cfg(test)]
pub(crate) use scan_trust::stage_one_shell_trust;
pub(crate) use types::{settings_of, ExtraPart, ReplyInput, Run, RunTrust, Trust};

#[cfg(test)]
pub(crate) use types::PRODUCER_NOT_VERIFIED;

/// Versions 2 to 5 added and removed fields of the settings (AD-372, AD-379, AD-384, AD-388).
/// Version 6 removes `insides` and makes `contracts` the node files of a marker-6 tree (path to text).
#[cfg(any(test, feature = "harness"))]
const PROTOCOL: &str = "archkeel-dual-run-6";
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
    /// The scan roots of the configuration, which the shell reads (AD-384). The model binds
    /// them to the scope of the reply, so they are not the word of the caller.
    roots: Vec<String>,
}

/// The frame of one request. An error is a request that the core cannot read.
#[cfg(any(test, feature = "harness"))]
pub(crate) fn answer(input: &[u8]) -> Result<Answered, String> {
    let request: DualRunRequest = decode(input, PROTOCOL)?;
    bounded(&request)?;
    let nodes: BTreeMap<String, Vec<u8>> = request
        .contracts
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .collect();
    let path = archkeel_contract::policy::NODE_FILE.to_owned();
    let contract = nodes.get(&path).cloned().ok_or_else(|| {
        format!(
            "{}: the node files hold no root node `{path}`",
            request.case
        )
    })?;
    let producer = producer(request.collector_argv.as_ref());
    run(
        Run {
            window_reviews: None,
            topology: false,
            explorer: false,
            deployment: crate::connectors::Deployment::default(),
            case: request.case,
            path,
            contract,
            tree: RunTree::Supplied(nodes),
            reply: ReplyInput::bytes(request.reply.map(|bytes| hex(&bytes.hex)).transpose()?),
            sections: request::sections(&request.sections)?,
            namespace: request.namespace,
            roots: request.roots,
            report: true,
            fixed_runtime_load: None,
            trust: RunTrust::Harness {
                profile: request.profile,
                standard_library: request.standard_library,
                producer,
            },
            collect: None,
            documents: None,
            sdk_libraries: Vec::new(),
            scope_hold: None,
            entry_points: None,
            part_id: None,
            others: Vec::new(),
        },
        None,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "the engine path of one request is one ordered sequence (AD-1090 adds two lines)"
)]
pub(crate) fn evaluate(run: Run, clock: Option<&PhaseClock>) -> Result<EvaluatedScan, String> {
    let evaluating = clock.map(PhaseClock::now);
    let mut engine = Engine::default();
    let reply = ingest(&mut engine, run.reply);
    let input = ContractInput {
        path: run.path,
        bytes: run.contract,
    };
    #[cfg(any(test, feature = "harness"))]
    let mut shared_nodes = BTreeMap::new();
    let contract = match run.tree {
        RunTree::Prepared(usable) => engine.install_contract(*usable),
        #[cfg(any(test, feature = "harness"))]
        RunTree::Supplied(nodes) => {
            if matches!(&run.trust, RunTrust::ShellCheck { base: Some(_) }) {
                shared_nodes.clone_from(&nodes);
            }
            engine.take_contract(nodes)
        }
    };
    let namespace = run.namespace.clone();
    let (trust, base): (Trust, Option<String>) = match run.trust {
        RunTrust::Linked {
            collector,
            file_sizes,
        } => (
            linked_trust(collector, file_sizes, run.namespace, engine.reply()),
            None,
        ),
        #[cfg(any(test, feature = "harness"))]
        RunTrust::ShellCheck { base } => {
            // Both commits use the baseline contract (AD-399).
            let gap = base.as_deref().and_then(|bytes| {
                base::gap(
                    bytes,
                    engine.reply(),
                    base::Shared {
                        namespace: run.namespace.clone(),
                        input: input.clone(),
                        nodes: shared_nodes,
                        roots: run.roots.clone(),
                    },
                )
            });
            (
                scan_trust::stage_one_shell_trust(run.namespace, engine.reply()),
                gap,
            )
        }
        #[cfg(any(test, feature = "harness"))]
        RunTrust::Harness {
            profile,
            standard_library,
            producer,
        } => (
            Trust {
                settings: Settings::new(run.namespace, profile, standard_library)
                    .with_producer(producer),
                gap: None,
            },
            None,
        ),
    };
    let explorer_enabled = run.explorer && trust.gap.is_none();
    let tag = run.part_id.clone();
    engine.set_part(tag.clone());
    let connectors = if explorer_enabled && tag.is_some() {
        crate::connectors::measure(
            tag.as_deref()
                .zip(engine.reply())
                .into_iter()
                .map(|(id, reply)| (id, reply, run.entry_points.as_ref()))
                .chain(
                    run.others
                        .iter()
                        .filter(|part| part.trust.gap.is_none())
                        .map(|part| (part.id.as_str(), &part.reply, part.entry_points.as_ref())),
                ),
            &run.deployment,
        )
    } else {
        Vec::new()
    };
    let (mut measures, files) = engine
        .reply()
        .filter(|_| explorer_enabled || run.others.is_empty())
        .and_then(|reply| archkeel_model::measure_facts(reply.facts()))
        .unzip();
    let mut explorer = archkeel_report::explorer_parts(
        engine
            .reply()
            .map(archkeel_admission::Ingested::facts_with_origin),
        explorer_enabled,
        run.entry_points,
        files,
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
    let mut collection_gaps = frame_parts::collection_gaps(engine.reply());
    for gap in &mut collection_gaps {
        gap.part = tag.clone();
    }
    let mut rows = Rows {
        explorer: &mut explorer,
        locations: &mut locations,
        gaps: &mut collection_gaps,
    };
    // Measure part-join work only when there are further parts so single-part scans keep
    // `join == Duration::ZERO` with zero extra clock reads.
    let joining_parts = (!run.others.is_empty())
        .then(|| clock.map(PhaseClock::now))
        .flatten();
    let joined = join_parts(
        &mut engine,
        run.others,
        &mut rows,
        (&input, run.explorer, run.fixed_runtime_load.is_some()),
    )?;
    let mut join_time = PhaseClock::elapsed(clock, joining_parts);
    // The measures of one part do not state the system: they are not measured.
    if !joined.ids.is_empty() {
        measures = None;
    }
    let contract_digest = archkeel_facts::identity::sha256_hex(&input.bytes);
    let contract_revision = engine.contract_revision().unwrap_or_default();
    engine.hold_unverified_reply(trust.gap.or(joined.gap.clone()));
    engine.answer(Request::Settings(settings.clone()));
    // Trigger the one cached model derivation here so `Graph::join` time is captured into `join`.
    let deriving = clock.map(PhaseClock::now);
    join_time += engine.derive_timed(clock);
    let model_derivation = PhaseClock::elapsed(clock, deriving);
    let path = input.path;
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
    );
    let mut named = named(&contract, &engine, &path);
    if matches!(contract, ContractState::Parsed(_)) {
        named.fixed_runtime_load = run.fixed_runtime_load;
    }
    let fixed_runtime_load_id = named
        .fixed_runtime_load
        .as_ref()
        .map(FixedRuntimeLoadRule::id);
    let holds = crate::rules::Holds {
        base,
        window_reviews: run.window_reviews,
        allowance_path: hygiene.allowance_path,
        excluded_tests: run.scope_hold.map(|why| (None, why)),
    };
    named.rules.extend(hygiene.rules);
    named.notes.extend(hygiene.notes);
    let crate::rules::Ruled {
        ruling,
        links,
        sections,
        eval_time,
        report_time,
    } = engine
        .rule(
            named,
            &file_sizes,
            holds,
            run.topology,
            &run.sections,
            clock,
        )
        .map_err(|problem| format!("{}: an inconsistent frame: {problem}", run.case))?;
    let topology = run.topology.then(|| {
        let facts: Vec<_> = engine
            .reply()
            .map(|reply| (tag.as_deref(), reply.facts()))
            .into_iter()
            .chain(
                engine
                    .others()
                    .iter()
                    .map(|(reply, _, part)| (part.as_deref(), reply.facts())),
            )
            .collect();
        archkeel_report::project_topology(
            engine.models(),
            &facts,
            ruling.scope(),
            &links,
            explorer_enabled,
        )
    });
    let explain = Some(engine.explain(&ruling));
    let (rows, sections) = archkeel_report::split_sections(sections);
    let names_a_gap = report.is_err()
        || !ruling.unsupported().is_empty()
        || !sections.is_empty()
        || !matches!(reply, ReplyCheck::Files(_))
        || !matches!(contract, ContractState::Parsed(_));
    let node_walk = engine
        .usable()
        .map(|usable| usable.node_walk.clone())
        .filter(|walk| !walk.excluded.is_empty());
    let parts = Parts {
        explorer,
        connectors,
        measures,
        measures_state: (!joined.ids.is_empty()).then_some("NOT_MEASURED"),
        file_sizes: frame_parts::published_file_sizes(engine.usable(), &file_sizes),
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
        contract_revision,
        collection_gaps,
        gaps: crate::gap_rows::gap_rows(&ruling),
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
            node_walk,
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
        tag.as_deref(),
    );
    for ((id, snapshot), (reply, _, _)) in joined.ids.iter().zip(engine.others()) {
        let mut coverage = collection_frame::ScopedCoverage::of(reply, snapshot, Some(id));
        coverage.observe_records(reply, ruling.cited_facts());
        verification.coverage.push(coverage);
    }
    let rendering = clock.map(PhaseClock::now);
    let mut timings = Phases::evaluated_with_join(evaluating, rendering, join_time);
    timings.model_derivation = model_derivation;
    timings.eval_rules = eval_time;
    timings.report_ruling = report_time;
    Ok(EvaluatedScan {
        ruling,
        parts,
        verification,
        case: run.case,
        names_a_gap,
        timings,
    })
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

/// The gaps of the request: a contract that the core cannot use names the whole
/// contract, and a UML target has its UNKNOWN row (AD-470). A refused or absent reply gives no
/// model, so the report writes no PASS. The report adds the gaps of the model and writes the
/// status (AD-388).
fn named(contract: &ContractState, engine: &Engine, path: &str) -> CoreInputs {
    let contract = match contract {
        ContractState::Parsed(_) => None,
        ContractState::Refused(message) => Some((
            format!("refused: {message}"),
            archkeel_facts::reason::GapKind::ContractRefused,
        )),
    };
    CoreInputs {
        contract,
        uml: crate::contract::uml_row(engine.usable(), path),
        ..CoreInputs::default()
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
#[path = "../tests/unit/dual_run_tests.rs"]
mod tests;

#[cfg(test)]
#[cfg(test)]
#[path = "../tests/unit/hostile_tests.rs"]
mod hostile_tests;
