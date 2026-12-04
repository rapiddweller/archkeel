// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish observations and the measured scope of the producer that supplied them.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_collect::Scanned;
use archkeel_facts::envelope::{Adapter, CollectionState, Input, ScopeStates};
use archkeel_facts::identity::{evidence_id, sha256_hex};
use archkeel_facts::ids::FactId;
use archkeel_facts::indirect_calls::IndirectCalls;
use archkeel_facts::page_load::PageLoad;
use archkeel_facts::request::Snapshot;
use archkeel_facts::{GapFact, Record, Section};
use archkeel_model::Settings;
use archkeel_store::Ingested;
use serde::Serialize;
use serde_json::Value;

use super::frame_parts::{collection_gaps, Collect, CollectionGap, Location, COMPLETED, ENGINE};
use super::{Answered, Phases, RunMode};
use archkeel_report::{explorer_parts, ExplorerPart, ObservedFile};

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
        .flat_map(|reply| &reply.reply().facts.evidence)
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
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub(crate) struct ScopedCoverage {
    part: Option<String>,
    producer: Adapter,
    snapshot: Snapshot,
    source_digest: String,
    roots: Vec<String>,
    inputs: Vec<Input>,
    selected_files: Vec<String>,
    /// An older archive without states carries no measurement for these streams.
    states: Option<ScopeStates>,
    /// Coverage of the optional Explorer observations for this collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    explorer_state: Option<CollectionState>,
    gap_ids: Vec<FactId>,
    linked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_observations: Option<SourceObservations>,
}

/// Outputs of the source collectors, scoped by the enclosing collection.
#[derive(Clone, Serialize, schemars::JsonSchema)]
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
    pub(super) fn of(
        reply: &Ingested,
        snapshot: &Snapshot,
        part: Option<&str>,
        explorer: bool,
    ) -> Self {
        let facts = &reply.reply().facts;
        let dynamic_imports = facts
            .sections
            .iter()
            .filter_map(|section| match section {
                Section::Unknowns(records) => Some(records),
                _ => None,
            })
            .flatten()
            .filter(|record| matches!(record.data, GapFact::DynamicImportLimit(_)))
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
            explorer_state: explorer_state(
                explorer,
                reply.linked(),
                &facts.sections,
                facts.coverage.scope_states,
                usize::try_from(facts.coverage.files_parsed).ok()
                    == Some(facts.coverage.selected_files.len())
                    && facts.coverage.files_read == facts.coverage.files_parsed,
            ),
            gap_ids: facts
                .coverage
                .gaps
                .iter()
                .map(|gap| gap.id.clone())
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
            .reply()
            .facts
            .sections
            .iter()
            .filter_map(|section| observed(section, &ids))
            .collect();
    }
}

fn explorer_state(
    requested: bool,
    linked: bool,
    sections: &[Section],
    states: Option<ScopeStates>,
    all_files_parsed: bool,
) -> Option<CollectionState> {
    if !requested {
        return Some(CollectionState::NotRequested);
    }
    if !linked {
        return None;
    }
    let imports = sections.iter().any(|s| matches!(s, Section::Imports(_)));
    let symbols = sections.iter().any(|s| matches!(s, Section::Symbols(_)));
    let calls = sections.iter().any(|s| matches!(s, Section::Calls(_)));
    Some(
        if !imports
            && !symbols
            && !calls
            && all_files_parsed
            && states.is_some_and(|states| {
                states.source == CollectionState::Complete
                    && states.source_calls == CollectionState::Unsupported
            })
        {
            CollectionState::Unsupported
        } else if all_files_parsed
            && imports
            && symbols
            && calls
            && states.is_some_and(|states| {
                states.source == CollectionState::Complete
                    && states.source_calls == CollectionState::Complete
            })
        {
            CollectionState::Complete
        } else {
            CollectionState::Partial
        },
    )
}

#[cfg(test)]
mod explorer_state_tests {
    use super::*;

    #[test]
    fn states_follow_the_request_and_delivered_streams() {
        let all = [
            Section::Imports(vec![]),
            Section::Symbols(vec![]),
            Section::Calls(vec![]),
        ];
        let states = Some(ScopeStates {
            source: CollectionState::Complete,
            windows: CollectionState::Complete,
            source_calls: CollectionState::Complete,
        });
        assert_eq!(
            explorer_state(false, true, &all, states, true),
            Some(CollectionState::NotRequested)
        );
        assert_eq!(explorer_state(true, false, &all, states, true), None);
        let unsupported = Some(ScopeStates {
            source_calls: CollectionState::Unsupported,
            ..states.unwrap()
        });
        assert_eq!(
            explorer_state(true, true, &[], unsupported, true),
            Some(CollectionState::Unsupported)
        );
        assert_eq!(
            explorer_state(true, true, &[], unsupported, false),
            Some(CollectionState::Partial)
        );
        assert_eq!(
            explorer_state(true, true, &all[..1], states, true),
            Some(CollectionState::Partial)
        );
        assert_eq!(
            explorer_state(true, true, &all, None, true),
            Some(CollectionState::Partial)
        );
        assert_eq!(
            explorer_state(true, true, &all, states, true),
            Some(CollectionState::Complete)
        );
        assert_eq!(
            explorer_state(true, true, &all, states, false),
            Some(CollectionState::Partial)
        );
    }
}

fn observed(section: &Section, ids: &BTreeSet<&str>) -> Option<Section> {
    fn rows<T: Clone>(records: &[Record<T>], ids: &BTreeSet<&str>) -> Vec<Record<T>> {
        records
            .iter()
            .filter(|row| ids.contains(row.id.as_str()))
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

/// Eval's verdict and scope, also used to decide the system.
pub(crate) struct Verification {
    pub(crate) status: archkeel_report::Status,
    pub(crate) scope: Result<(), String>,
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
        explorer: bool,
    ) -> Self {
        let scope = match ruling.scope() {
            archkeel_report::RunScope::Complete => Ok(()),
            archkeel_report::RunScope::Open(reason) => Err(reason.to_string()),
        };
        let coverage = match (reply, collect) {
            (Some(reply), Some(Collect::Derived { request, .. })) => {
                let mut coverage = ScopedCoverage::of(reply, &request.snapshot, part, explorer);
                coverage.observe_records(reply, ruling.cited_facts());
                vec![coverage]
            }
            _ => Vec::new(),
        };
        Self {
            status: ruling.status(),
            scope,
            coverage,
        }
    }
}

/// The frame of a completed Discovery. It has no contract or architecture verdict.
#[derive(Serialize, schemars::JsonSchema)]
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
    locations: BTreeMap<String, Location>,
}

/// Publish validated collector records without creating a model or invoking eval.
pub(crate) fn discovered(
    scanned: &Scanned,
    html: bool,
    explorer: bool,
) -> Result<Answered, String> {
    let reply = &scanned.reply;
    let frame = serde_json::to_value(Discovered {
        protocol: "archkeel-core-frame-2",
        engine: ENGINE,
        mode: RunMode::Discovery,
        outcome: super::frame_parts::COMPLETED,
        coverage: vec![ScopedCoverage::of(
            reply,
            &scanned.request.snapshot,
            None,
            explorer,
        )],
        explorer: explorer_parts(Some(&reply.reply().facts), explorer, scanned.entry_points()),
        collection_gaps: collection_gaps(Some(reply)),
        locations: recorded_locations(Some(reply)),
    })
    .map_err(|error| error.to_string())?;
    let Value::Object(frame) = frame else {
        return Err("Discovery did not produce a frame object".to_owned());
    };
    let html = html.then(|| archkeel_report::page(&frame));
    Ok(Answered {
        frame,
        html,
        names_a_gap: false,
        timings: Some(Phases {
            prepare: scanned.prepared,
            collect: scanned.collected,
            validate: scanned.validated,
            ..Phases::default()
        }),
        timings_asked: false,
    })
}
