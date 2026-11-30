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
    /// Evidence IDs of the recorded sites, in collector order.
    pub evidence: Vec<String>,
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
                evidence: gap
                    .evidence_ids
                    .iter()
                    .map(|id| id.as_str().to_owned())
                    .collect(),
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
    /// The kind of evidence that keeps this window open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) diagnosis: Option<WindowDiagnosis>,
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
    if needs.constructs() {
        windows.extend(expansion_windows(facts));
    }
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
                window.diagnosis = None;
                "Accepted under a contract decision."
            }
            Decision::Stale => "Entry stale: review the current site and entry content.",
            Decision::Open => "Entry not approved: review the contract decision.",
        };
    }
    windows
}

fn expansion_windows(facts: &Facts) -> impl Iterator<Item = (String, Window)> + '_ {
    let mut expansions = facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Constructs(records) => Some(records),
            _ => None,
        })
        .flatten()
        .filter(|record| matches!(record.data, archkeel_facts::ConstructFact::RustExpansion(_)))
        .peekable();
    let evidence: BTreeMap<_, _> = expansions
        .peek()
        .map(|_| {
            facts
                .evidence
                .iter()
                .map(|place| (&place.id, place))
                .collect()
        })
        .unwrap_or_default();
    expansions.map(move |record| {
        let id = record.id.as_str().to_owned();
        let site = record.evidence_ids.first().and_then(|id| evidence.get(id));
        (
            id.clone(),
            Window {
                id,
                cause: record.title.clone(),
                action: "Record the macro expansion to decide its constructs.",
                evidence: record
                    .evidence_ids
                    .iter()
                    .map(|id| id.as_str().to_owned())
                    .collect(),
                file: site.map(|place| place.file.clone()),
                line: site.map(|place| place.line),
                approval: None,
                pattern_site: None,
                no_effect: None,
                diagnosis: Some(WindowDiagnosis::BuildEffect),
            },
        )
    })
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
        diagnosis: Some(WindowDiagnosis::of(&gap.data)),
    };
    (id, found)
}

/// The evidence behind an open window. It is not a rule input (AD-1900).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowDiagnosis {
    /// A caller site lacks the evidence to select an implementation.
    MissingCallEvidence,
    /// The evidence permits selection at run time without proving the target.
    RuntimeSelection,
    /// The build does not provide facts that settle the pair.
    BuildEffect,
    /// The record has no evidence that classifies the first hop.
    UncheckedFirstHop,
}

impl WindowDiagnosis {
    /// All diagnoses that the rule catalog publishes.
    pub const ALL: &'static [Self] = &[
        Self::MissingCallEvidence,
        Self::RuntimeSelection,
        Self::BuildEffect,
        Self::UncheckedFirstHop,
    ];

    fn of(gap: &GapFact) -> Self {
        use archkeel_facts::data::DispatchCause;

        let Some(hold) = data_of(gap).rust_dispatch.as_deref() else {
            return match gap {
                GapFact::SourceResolutionGap(_)
                | GapFact::DynamicImportLimit(_)
                | GapFact::ExceptionGap { .. } => Self::RuntimeSelection,
                _ => Self::UncheckedFirstHop,
            };
        };
        match hold.cause {
            DispatchCause::NoFacts | DispatchCause::NoImpl | DispatchCause::Incomplete => {
                Self::BuildEffect
            }
            DispatchCause::Reached | DispatchCause::NonAdtSelf
                if hold.caller.as_ref().is_some_and(|site| site.line.is_some()) =>
            {
                Self::MissingCallEvidence
            }
            DispatchCause::Reached | DispatchCause::NonAdtSelf => Self::RuntimeSelection,
        }
    }
}

#[cfg(test)]
mod tests {
    use archkeel_facts::data::{DispatchCause, DispatchHold, DispatchSite, GapData};

    use super::{GapFact, WindowDiagnosis};

    #[test]
    fn diagnosis_distinguishes_a_caller_site_build_facts_and_unchecked_pairs() {
        use DispatchCause::{Incomplete, NoFacts, NoImpl, NonAdtSelf, Reached};
        use WindowDiagnosis::{
            BuildEffect, MissingCallEvidence, RuntimeSelection, UncheckedFirstHop,
        };

        for (cause, line, expected) in [
            (Some(Reached), Some(1), MissingCallEvidence),
            (Some(Reached), None, RuntimeSelection),
            (Some(NonAdtSelf), None, RuntimeSelection),
            (Some(NoFacts), Some(1), BuildEffect),
            (Some(NoImpl), None, BuildEffect),
            (Some(Incomplete), None, BuildEffect),
            (None, None, UncheckedFirstHop),
        ] {
            let mut gap = GapData::at("a possible dispatch", "app.target");
            gap.rust_dispatch = cause.map(|cause| {
                Box::new(DispatchHold {
                    source: "app.source".to_owned(),
                    target: "app.target".to_owned(),
                    cause,
                    configuration: "default".to_owned(),
                    detail: None,
                    caller: Some(DispatchSite {
                        file: "src/lib.rs".to_owned(),
                        line,
                    }),
                    implementation: None,
                })
            });
            assert_eq!(WindowDiagnosis::of(&GapFact::CollectionGap(gap)), expected);
        }
    }
}
