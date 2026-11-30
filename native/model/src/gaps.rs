// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The coverage gaps of a reply as a reader needs them (AD-484): the id, the kind, the text and
//! the two modules of a pair gap. `whole` is the answer of the scope proof itself: the same
//! class as `coverage::incomplete` counts (`gap_class::Class`), so a page never recomputes it.

use std::collections::BTreeMap;

use archkeel_facts::envelope::{Coverage, Facts};
use archkeel_facts::{GapFact, Record, Section};
use serde::Serialize;

use crate::coverage::data_of;
use crate::gap_class::{has_site, Class, Nature};
use crate::window_approval::{self, Decision};

/// One coverage gap of the reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageGap {
    /// The id of the gap.
    pub id: String,
    /// The kind of the gap.
    pub kind: String,
    /// The short title of the gap.
    pub title: String,
    /// The source module of a gap between two modules.
    pub source: Option<String>,
    /// The module of the gap.
    pub module: Option<String>,
    /// The gap leaves the whole scope unknown, so it holds each rule: no contract can drop it,
    /// and it states no effect (AD-564).
    pub whole: bool,
    /// The compiler evidence for a retained Rust dispatch pair, if the collector checked it.
    pub rust_dispatch: Option<Box<archkeel_facts::data::DispatchHold>>,
}

/// The coverage gaps of a reply, in the order of the reply.
pub(crate) fn coverage_gaps(coverage: &Coverage, classes: &[Class]) -> Vec<CoverageGap> {
    coverage
        .gaps
        .iter()
        .zip(classes)
        .map(|(gap, class)| {
            let data = data_of(&gap.data);
            CoverageGap {
                id: gap.id.as_str().to_owned(),
                kind: gap.kind().as_str().to_owned(),
                title: gap.title.clone(),
                source: data.source_module.as_ref().map(|m| m.as_str().to_owned()),
                module: data.module.as_ref().map(|m| m.as_str().to_owned()),
                whole: *class == Class::Whole,
                rust_dispatch: data.rust_dispatch.clone(),
            }
        })
        .collect()
}

/// A runtime effect that the scan cannot bound.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Window {
    /// The gap identity, also used by the rules that read its effect.
    pub id: String,
    /// The cause that the collector observed.
    pub cause: String,
    /// The first action to bound the effect.
    pub action: &'static str,
    /// The location IDs of the gap, with the primary site first.
    pub evidence: Vec<String>,
    /// The file when the collector reports a site without a location ID.
    pub file: Option<String>,
    /// The line of that site, if available.
    pub line: Option<i64>,
    /// The decision that closed this window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<crate::window_approval::WindowDecision>,
    /// The typed site facts available for a candidate pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pattern_site: Option<crate::window_patterns::PatternSite>,
    /// Each reading rule and the reason the window cannot change it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_effect: Option<BTreeMap<String, &'static str>>,
}

impl Window {
    /// The ID of the pattern that approved this window, if a pattern approved it.
    pub fn approved_pattern_id(&self) -> Option<&str> {
        self.approval.as_ref()?.pattern_id.as_deref()
    }

    /// True when the window still needs a proof or approval.
    pub fn is_open(&self) -> bool {
        self.approval.is_none() && self.no_effect.is_none()
    }
}

pub(crate) fn windows(
    facts: &Facts,
    classes: &[Class],
    observed: impl Fn(&str) -> bool,
    trojan_horses: &crate::door_reach::TrojanHorses,
    needs: &crate::needs::Needs,
    pattern_inputs: &BTreeMap<String, Option<String>>,
) -> BTreeMap<String, Window> {
    let coverage = facts
        .coverage
        .gaps
        .iter()
        .zip(classes)
        .filter_map(|(gap, class)| {
            (crate::gap_class::nature(gap, *class, &observed) == Nature::Window).then_some(gap)
        });
    let dynamic = facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Unknowns(records) => Some(records),
            _ => None,
        })
        .flatten()
        .filter(|gap| matches!(gap.data, GapFact::DynamicImportLimit(_)) && has_site(gap));
    let mut windows: BTreeMap<_, _> = coverage.clone().chain(dynamic).map(window).collect();
    let mut decisions = window_approval::decisions(
        |id| windows.contains_key(id),
        needs.trojan_horses(),
        trojan_horses,
        facts,
    );
    for (id, site, decision) in
        crate::window_patterns::observed(facts, coverage, needs, pattern_inputs)
    {
        if let Some(window) = windows.get_mut(id) {
            window.pattern_site = Some(site);
        }
        if let Some(decision) = decision {
            decisions
                .entry(id)
                .and_modify(|prior| *prior = Decision::Open)
                .or_insert(decision);
        }
    }
    for (gap, decision) in decisions {
        let Some(window) = windows.get_mut(gap) else {
            continue;
        };
        window.action = match decision {
            Decision::Approved(approval) => {
                window.approval = Some(approval);
                "Accepted under a contract decision."
            }
            Decision::Stale => "Entry stale: review the current site and entry content.",
            Decision::Open => "Entry not approved: review the contract decision.",
        };
    }
    windows
}

fn window(gap: &Record<GapFact>) -> (String, Window) {
    let data = data_of(&gap.data);
    let id = gap.id.as_str().to_owned();
    let found = Window {
        id: id.clone(),
        cause: gap.title.clone(),
        action: "Make it a door: replace the runtime effect with written structure.",
        evidence: gap
            .evidence_ids
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
        file: data.file.clone(),
        line: data.line,
        approval: None,
        pattern_site: None,
        no_effect: None,
    };
    (id, found)
}
