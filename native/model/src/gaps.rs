// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The coverage gaps of a reply as a reader needs them (AD-484): the id, the kind, the text and
//! the two modules of a pair gap. `whole` is the answer of the scope proof itself: the same
//! class as `coverage::incomplete` counts (`gap_class::Class`), so a page never recomputes it.

use std::collections::BTreeMap;

use archkeel_facts::data::{GapEffect, RuntimeSiteKind};
use archkeel_facts::envelope::{Coverage, Facts};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::indirect_calls::{IndirectCalls, IndirectSite};
use archkeel_facts::{GapFact, Record, Section};
use serde::Serialize;

use crate::coverage::data_of;
use crate::gap_class::{has_site, Class, EffectGap, Nature};
use crate::window_approval::Decision;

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
    /// The gap can hide a runtime window.
    pub window_inventory_incomplete: bool,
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
                window_inventory_incomplete: data.window_inventory_incomplete,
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
    /// The contract window kind stated by the collector.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_kind: Option<RuntimeSiteKind>,
    /// The exact runtime site available for review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_site: Option<archkeel_facts::data::RuntimeSite>,
    /// The decision that closed this window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<crate::window_approval::WindowDecision>,
    /// The kind of evidence that keeps this window open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) diagnosis: Option<WindowDiagnosis>,
}

impl Window {
    /// The ID of the pattern that approved this window, if a pattern approved it.
    pub fn approved_pattern_id(&self) -> Option<&str> {
        self.approval
            .as_ref()
            .map(|approval| approval.pattern_id.as_str())
    }

    /// True when the window still needs a proof or approval.
    pub fn is_open(&self) -> bool {
        self.approval.is_none()
    }
}

pub(crate) fn windows(
    facts: &Facts,
    classes: &[Class],
    observed: impl Fn(&str) -> bool,
    needs: &crate::needs::Needs,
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
    let mut decisions = BTreeMap::new();
    let mut site_counts = BTreeMap::<_, u64>::new();
    for gap in &facts.coverage.gaps {
        let data = data_of(&gap.data);
        if let (Some(site), Some(kind)) = (data.runtime_site.as_ref(), data.runtime_site_kind) {
            *site_counts.entry((kind, site)).or_default() += 1;
        }
    }
    for gap in &facts.coverage.gaps {
        let data = data_of(&gap.data);
        let (Some(site), Some(kind)) = (data.runtime_site.as_ref(), data.runtime_site_kind) else {
            continue;
        };
        let Some(count) = site_counts
            .get(&(kind, site))
            .and_then(|count| u32::try_from(*count).ok())
        else {
            continue;
        };
        let Some(approval) =
            crate::window_patterns::site_approval(site, kind, count, &needs.window_patterns)
        else {
            continue;
        };
        decisions
            .entry(gap.id.as_str())
            .and_modify(|prior| *prior = Decision::Open)
            .or_insert(Decision::Approved(approval));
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
            Decision::Open => "Entry not approved: review the contract decision. Make it a door: replace the runtime effect with written structure. Or approve it in the contract with a reason.",
        };
    }
    if let Some(inventory) = &facts.indirect_calls {
        windows.extend(indirect_windows(inventory, &needs.window_patterns));
    }
    windows
}

/// One typed window for each workspace indirect call site of the build receipt. The key is the caller
/// module and the full span for reporting.
fn indirect_windows(
    inventory: &IndirectCalls,
    patterns: &[archkeel_contract::window_patterns::WindowPattern],
) -> Vec<(String, Window)> {
    inventory
        .sites
        .iter()
        .filter_map(|call| {
            let runtime_site = call.runtime_site.as_ref()?;
            let site = &call.site;
            let id = indirect_window_id(site)?;
            let kinds: Vec<_> = call.kinds.iter().map(|kind| format!("{kind:?}")).collect();
            let effect = if call
                .kinds
                .contains(&archkeel_facts::indirect_calls::IndirectKind::CallbackHandover)
            {
                "Rust hands over a callback whose target is unknown"
            } else {
                "A Rust call chooses its callee at run time"
            };
            let cause = format!("{effect} ({}) in {}", kinds.join(", "), site.caller);
            let approval = crate::window_patterns::site_approval(
                runtime_site,
                RuntimeSiteKind::RustDispatch,
                1,
                patterns,
            );
            let action = if approval.is_some() {
                "Accepted under a contract decision."
            } else {
                "Replace the indirect call with written structure or approve the exact operation."
            };
            let window = Window {
                id: id.clone(),
                cause,
                action,
                evidence: Vec::new(),
                file: Some(site.file.clone()),
                line: i64::try_from(site.line).ok(),
                window_kind: Some(RuntimeSiteKind::RustDispatch),
                runtime_site: Some(runtime_site.clone()),
                approval,
                diagnosis: None,
            };
            Some((id, window))
        })
        .collect()
}

/// Include the outgoing edge effects of verified Rust calls in the runtime window read set.
pub(super) fn effects(facts: &Facts, classes: &[Class]) -> Vec<EffectGap> {
    let mut effects = crate::gap_class::effect_gaps(&facts.coverage, classes);
    if let Some(inventory) = &facts.indirect_calls {
        effects.extend(inventory.sites.iter().filter_map(|call| {
            call.runtime_site.as_ref()?;
            Some(EffectGap {
                id: indirect_window_id(&call.site)?,
                effect: GapEffect::Edges {
                    sources: vec![ModuleName::new(call.module.as_deref()?)],
                },
            })
        }));
    }
    effects
}

fn indirect_window_id(site: &IndirectSite) -> Option<String> {
    crate::window_patterns::indirect_anchor(site).map(|anchor| format!("INDIRECT-{anchor}"))
}

fn window(gap: &Record<GapFact>) -> (String, Window) {
    let data = data_of(&gap.data);
    let id = gap.id.as_str().to_owned();
    let found = Window {
        id: id.clone(),
        cause: gap.title.clone(),
        action: "Make it a door: replace the runtime effect with written structure. Or approve it in the contract with a reason.",
        evidence: gap
            .evidence_ids
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
        file: data.file.clone(),
        line: data.line,
        window_kind: data.runtime_site_kind,
        runtime_site: data.runtime_site.clone(),
        approval: None,
        diagnosis: Some(WindowDiagnosis::of(&gap.data)),
    };
    (id, found)
}

/// The evidence behind an open window. It is not a rule input (AD-1900).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowDiagnosis {
    /// The evidence permits selection at run time without proving the target.
    RuntimeSelection,
    /// The record has no evidence that classifies the first hop.
    UncheckedFirstHop,
}

impl WindowDiagnosis {
    /// All diagnoses that the rule catalog publishes.
    pub const ALL: &'static [Self] = &[Self::RuntimeSelection, Self::UncheckedFirstHop];

    fn of(gap: &GapFact) -> Self {
        match gap {
            GapFact::SourceResolutionGap(_)
            | GapFact::DynamicImportLimit(_)
            | GapFact::ExceptionGap { .. } => Self::RuntimeSelection,
            _ => Self::UncheckedFirstHop,
        }
    }
}
