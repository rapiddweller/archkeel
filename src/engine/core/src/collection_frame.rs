// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assemble scan responses with the observations and measured scope of each producer.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_admission::Ingested;
use archkeel_facts::envelope::{Adapter, Input, ScopeStates};
use archkeel_facts::identity::{evidence_id, sha256_hex};
use archkeel_facts::ids::FactId;
use archkeel_facts::indirect_calls::IndirectCalls;
use archkeel_facts::limitation::Limitation;
use archkeel_facts::page_load::PageLoad;
use archkeel_facts::request::SourceInput;
use archkeel_facts::{GapFact, Record, Section};
use archkeel_model::Settings;
use archkeel_runner::Scanned;
use serde::Serialize;
use serde_json::{Map, Value};

use super::frame_parts::{
    collection_gaps, Collect, CollectionGap, Location, Phases, RunMode, RunStop, COMPLETED, ENGINE,
};
use archkeel_report::{explorer_parts, ExplorerPart, ObservedFile};

/// Keep the large Discovery projection typed until the response is written.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Frame {
    Document(Map<String, Value>),
    Discovery(Box<Discovered>),
}

#[cfg(test)]
impl Frame {
    pub(crate) fn json(&self) -> Value {
        serde_json::to_value(self).expect("serializable frame")
    }
}

/// The frame document and whether it names an unsupported or refused part.
pub(crate) struct Answered {
    pub(crate) frame: Frame,
    /// HTML belongs to the scan response only.
    pub(crate) names_a_gap: bool,
    /// The seconds of the phases (#659). `None` when a scan was refused, in whole or in a part of a
    /// system run. Not part of the frame.
    pub(crate) timings: Option<Phases>,
    /// The request asked for the timings: the core then writes one timings line on standard error.
    pub(crate) timings_asked: bool,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(crate) struct StoppedScan {
    #[schemars(extend("const" = "archkeel-core-frame-2"))]
    protocol: &'static str,
    engine: &'static str,
    mode: RunMode,
    #[serde(flatten)]
    stop: RunStop,
}

impl Answered {
    /// Publish why a request stopped. No ruling is made for this result.
    pub(crate) fn stopped_scan(stop: RunStop, mode: RunMode) -> Result<Self, String> {
        let frame = serde_json::to_value(StoppedScan {
            protocol: "archkeel-core-frame-2",
            engine: ENGINE,
            mode,
            stop,
        })
        .map_err(|error| error.to_string())?;
        let Value::Object(frame) = frame else {
            return Err("the stopped scan did not produce a frame object".to_owned());
        };
        Ok(Self {
            frame: Frame::Document(frame),
            names_a_gap: true,
            timings: None,
            timings_asked: false,
        })
    }
}

/// Copy validated evidence, including the root contract citation that the settings made.
pub(super) fn locations(
    reply: Option<&Ingested>,
    path: &str,
    bytes: &[u8],
    settings: &Settings,
) -> BTreeMap<String, Location> {
    let mut found = recorded_locations(reply);
    if let Some(cite) = settings.contract_evidence(&sha256_hex(bytes)) {
        if let Some(line) = [0, 1]
            .into_iter()
            .find(|line| evidence_id(path, *line, *line, 0) == cite)
        {
            found.insert(
                cite.to_owned(),
                Location {
                    path: path.to_owned(),
                    line,
                    ..Location::default()
                },
            );
        }
    }
    found
}

fn recorded_locations(reply: Option<&Ingested>) -> BTreeMap<String, Location> {
    reply
        .into_iter()
        .flat_map(|reply| &reply.facts().evidence)
        .map(|evidence| {
            (
                evidence.id.as_str().to_owned(),
                Location {
                    path: evidence.file.clone(),
                    line: evidence.line.max(0),
                    end_line: Some(evidence.end_line),
                    column: Some(evidence.column),
                },
            )
        })
        .collect()
}

/// The producer, snapshot and selected inputs of one collection.
#[derive(Clone, Serialize, ::schemars::JsonSchema)]
pub(crate) struct ScopedCoverage {
    part: Option<String>,
    producer: Adapter,
    snapshot: SourceInput,
    source_digest: String,
    roots: Vec<String>,
    inputs: Vec<Input>,
    selected_files: Vec<String>,
    /// An older archive without states carries no measurement for these streams.
    states: Option<ScopeStates>,
    /// Why the optional source call navigation is partial (AD-4412). No verdict reads it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    source_call_limitations: Vec<String>,
    gap_ids: Vec<FactId>,
    linked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_observations: Option<SourceObservations>,
}

/// Outputs of the source collectors, scoped by the enclosing collection.
#[derive(Clone, Serialize, ::schemars::JsonSchema)]
struct SourceObservations {
    files: Vec<ObservedFile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cited_records: Vec<Section>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dynamic_imports: Vec<Record<GapFact>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_loads: Option<Vec<PageLoad>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compiler_indirect_calls: Option<IndirectCalls>,
}

impl ScopedCoverage {
    pub(super) fn of(reply: &Ingested, snapshot: &SourceInput, part: Option<&str>) -> Self {
        let facts = reply.facts();
        let dynamic_imports = facts
            .sections
            .iter()
            .filter_map(|section| match section {
                Section::Unknowns(records) => Some(records),
                _ => None,
            })
            .flatten()
            .filter(|record| matches!(record.payload(), GapFact::DynamicImportLimit(_)))
            .cloned()
            .collect();
        Self {
            part: part.map(str::to_owned),
            producer: facts.adapter.clone(),
            snapshot: snapshot.clone(),
            source_digest: facts.source.source_digest.clone(),
            roots: facts.source.scope.clone(),
            inputs: facts.inputs.clone(),
            selected_files: facts.coverage.selected_files.clone(),
            states: facts.coverage.scope_states,
            source_call_limitations: facts.coverage.source_call_limitations.clone(),
            gap_ids: facts
                .coverage
                .gaps
                .iter()
                .map(|gap| gap.fact_id().clone())
                .collect(),
            linked: reply.linked(),
            source_observations: Some(SourceObservations {
                files: facts.files.iter().map(ObservedFile::from).collect(),
                cited_records: Vec::new(),
                dynamic_imports,
                page_loads: facts.page_loads.clone(),
                compiler_indirect_calls: facts.indirect_calls.clone(),
            }),
        }
    }

    pub(super) fn observe_records<'a>(
        &mut self,
        reply: &Ingested,
        ids: impl Iterator<Item = &'a str>,
    ) {
        let Some(observations) = &mut self.source_observations else {
            return;
        };
        let ids: BTreeSet<_> = ids.collect();
        observations.cited_records = reply
            .facts()
            .sections
            .iter()
            .filter_map(|section| observed(section, &ids))
            .collect();
    }
}

fn observed(section: &Section, ids: &BTreeSet<&str>) -> Option<Section> {
    fn rows<T: Clone>(records: &[Record<T>], ids: &BTreeSet<&str>) -> Vec<Record<T>> {
        records
            .iter()
            .filter(|row| ids.contains(row.fact_id().as_str()))
            .cloned()
            .collect()
    }
    let section = match section {
        // The coverage carries measured imports even when no rule cites them.
        Section::Imports(records) => Section::Imports(records.clone()),
        Section::Symbols(records) => Section::Symbols(rows(records, ids)),
        Section::Calls(records) => Section::Calls(rows(records, ids)),
        Section::References(records) => Section::References(rows(records, ids)),
        Section::Bindings(records) => Section::Bindings(rows(records, ids)),
        Section::Constructs(records) => Section::Constructs(rows(records, ids)),
        Section::TypingSignals(records) => Section::TypingSignals(rows(records, ids)),
        // The coverage inventory and the dynamic-import list already carry window origins.
        Section::Unknowns(_) => return None,
    };
    (!section.is_empty()).then_some(section)
}

/// The coverage that a verification run binds to its frame.
pub(crate) struct Verification {
    pub(crate) coverage: Vec<ScopedCoverage>,
}

#[derive(Serialize)]
pub(super) struct VerificationBinding<'a> {
    mode: RunMode,
    outcome: &'static str,
    coverage: &'a [ScopedCoverage],
}

impl Verification {
    pub(super) fn binding(&self) -> VerificationBinding<'_> {
        VerificationBinding {
            mode: RunMode::Verification,
            outcome: COMPLETED,
            coverage: &self.coverage,
        }
    }

    pub(super) fn of(
        ruling: &archkeel_report::Ruling,
        reply: Option<&Ingested>,
        collect: &Option<Collect>,
        part: Option<&str>,
    ) -> Self {
        let coverage = match (reply, collect) {
            (Some(reply), Some(Collect::Derived { request, .. })) => {
                let mut coverage = ScopedCoverage::of(reply, &request.source, part);
                coverage.observe_records(reply, ruling.cited_facts());
                vec![coverage]
            }
            _ => Vec::new(),
        };
        Self { coverage }
    }
}

/// The frame of a completed Discovery. It has no contract or architecture verdict.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(crate) struct Discovered {
    #[schemars(extend("const" = "archkeel-core-frame-2"))]
    protocol: &'static str,
    engine: &'static str,
    #[schemars(extend("const" = "discovery"))]
    mode: RunMode,
    #[schemars(extend("const" = "completed"))]
    outcome: &'static str,
    coverage: Vec<ScopedCoverage>,
    explorer: Vec<ExplorerPart>,
    collection_gaps: Vec<CollectionGap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    connectors: Vec<crate::connectors::Connector>,
    locations: BTreeMap<String, Location>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    limitations: Vec<Limitation>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    limitations_recorded: bool,
}

/// Publish validated collector records without creating a model or invoking eval.
pub(crate) fn discovered(
    scans: &[(String, Scanned)],
    system: bool,
    failures: Vec<archkeel_runner::ProjectFailure>,
) -> Result<Answered, String> {
    let mut frame = Discovered {
        protocol: "archkeel-core-frame-2",
        engine: ENGINE,
        mode: RunMode::Discovery,
        outcome: COMPLETED,
        coverage: Vec::new(),
        explorer: Vec::new(),
        limitations: Vec::new(),
        limitations_recorded: !scans.is_empty() && failures.is_empty(),
        collection_gaps: failures.into_iter().map(CollectionGap::project).collect(),
        locations: BTreeMap::new(),
        connectors: Vec::new(),
    };
    let entries: Vec<_> = scans.iter().map(|(_, scan)| scan.entry_points()).collect();
    if system {
        let Some((_, primary)) = scans.first() else {
            return Err("system Discovery requires a part".to_owned());
        };
        let bindings = crate::connectors::read_bindings(primary)?;
        frame.connectors = crate::connectors::measure(
            scans
                .iter()
                .zip(&entries)
                .map(|((id, scan), entry)| (id.as_str(), &scan.reply, entry.as_ref())),
            &bindings,
        );
    }
    let mut phases = Phases::default();
    for ((id, scanned), entry) in scans.iter().zip(entries) {
        let part = system.then_some(id.as_str());
        let reply = &scanned.reply;
        frame
            .coverage
            .push(ScopedCoverage::of(reply, &scanned.request.source, part));
        let measures = archkeel_model::measure_facts(reply.facts()).map(|(_, rows)| rows);
        let mut inventory = explorer_parts(Some(reply.facts_with_origin()), true, entry, measures);
        let mut gaps = collection_gaps(Some(reply));
        if system {
            for item in &mut inventory {
                item.set_part(id.clone());
            }
            for gap in &mut gaps {
                gap.part = Some(id.clone());
            }
        }
        frame.explorer.extend(inventory);
        frame.collection_gaps.extend(gaps);
        frame.locations.extend(recorded_locations(Some(reply)));
        match &reply.facts().limitations {
            Some(items) => frame.limitations.extend_from_slice(items),
            None => frame.limitations_recorded = false,
        }
        phases.prepare += scanned.prepared;
        phases.prepare_repo += scanned.prepared.saturating_sub(scanned.producer_prepared);
        phases.prepare_producer += scanned.producer_prepared;
        phases.collect += scanned.collected;
        phases.validate += scanned.validated;
    }
    Ok(Answered {
        frame: Frame::Discovery(Box::new(frame)),
        names_a_gap: false,
        timings: Some(phases),
        timings_asked: false,
    })
}

#[cfg(test)]
#[path = "../tests/unit/frame_parts_tests.rs"]
mod tests;
