// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish observations and the measured scope of the producer that supplied them.

use std::collections::BTreeMap;

use archkeel_collect::Scanned;
use archkeel_facts::envelope::{Adapter, Input, ScopeStates};
use archkeel_facts::ids::FactId;
use archkeel_facts::indirect_calls::IndirectCalls;
use archkeel_facts::page_load::PageLoad;
use archkeel_facts::request::Snapshot;
use archkeel_facts::{GapFact, Record, Section};
use archkeel_store::Ingested;
use serde::Serialize;
use serde_json::Value;

use super::frame_parts::{collection_gaps, CollectionGap, Location, ENGINE};
use super::{Answered, Phases, RunMode, RunOutcome};

pub(super) fn recorded_locations(reply: Option<&Ingested>) -> BTreeMap<String, Location> {
    reply
        .into_iter()
        .flat_map(|reply| &reply.reply().facts.evidence)
        .map(|evidence| {
            (
                evidence.id.as_str().to_owned(),
                Location {
                    path: evidence.file.clone(),
                    line: evidence.line.max(0),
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
    gap_ids: Vec<FactId>,
    linked: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dynamic_imports: Vec<Record<GapFact>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_loads: Option<Vec<PageLoad>>,
}

impl ScopedCoverage {
    pub(super) fn of(reply: &Ingested, snapshot: &Snapshot, part: Option<&str>) -> Self {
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
            gap_ids: facts
                .coverage
                .gaps
                .iter()
                .map(|gap| gap.id.clone())
                .collect(),
            linked: reply.linked(),
            dynamic_imports,
            page_loads: facts.page_loads.clone(),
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
    explorer: Vec<crate::explorer::ExplorerPart>,
    collection_gaps: Vec<CollectionGap>,
    locations: BTreeMap<String, Location>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust_indirect_calls: Option<IndirectCalls>,
}

/// Publish validated collector records without creating a model or invoking eval.
pub(crate) fn discovered(scanned: &Scanned, html: bool) -> Result<Answered, String> {
    let reply = &scanned.reply;
    let frame = serde_json::to_value(Discovered {
        protocol: "archkeel-core-frame-2",
        engine: ENGINE,
        mode: RunMode::Discovery,
        outcome: super::frame_parts::COMPLETED,
        coverage: vec![ScopedCoverage::of(reply, &scanned.request.snapshot, None)],
        explorer: crate::explorer::parts(Some(reply), true, scanned.entry_points()),
        collection_gaps: collection_gaps(Some(reply)),
        locations: recorded_locations(Some(reply)),
        rust_indirect_calls: reply.reply().facts.indirect_calls.clone(),
    })
    .map_err(|error| error.to_string())?;
    let Value::Object(frame) = frame else {
        return Err("Discovery did not produce a frame object".to_owned());
    };
    let html = html.then(|| archkeel_report::page(&frame));
    Ok(Answered {
        frame,
        outcome: RunOutcome::Discovered,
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
