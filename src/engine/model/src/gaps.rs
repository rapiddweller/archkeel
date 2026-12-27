// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The coverage gaps of a reply as a reader needs them (AD-484): the id, the kind, the text and
//! the two modules of a pair gap. `whole` is the answer of the scope proof itself: the same
//! class as `coverage::incomplete` counts (`gap_class::Class`), so a page never recomputes it.

use std::collections::BTreeMap;

use archkeel_contract::window_patterns::WindowKind;
use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::{Coverage, Facts};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::indirect_calls::{IndirectCalls, IndirectSite};
use archkeel_facts::{GapFact, Record, Section};
use serde::Serialize;

use crate::coverage::data_of;
use crate::gap_class::{has_site, Class, EffectGap, Nature};

/// One coverage gap of the reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageGap {
    /// Imports explained by this gap, in source record order.
    pub unresolved_imports: Vec<crate::imports::UnresolvedImport>,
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
    /// A collector observed a call whose target is chosen at run time.
    pub dispatch: bool,
    /// The effect is limited to a read of a global name.
    pub global_read: bool,
    /// The gap can hide a runtime window.
    pub window_inventory_incomplete: bool,
    /// Evidence IDs of the recorded sites, in collector order.
    pub evidence: Vec<String>,
}

/// The coverage gaps of a reply, in the order of the reply.
pub(crate) fn coverage_gaps(
    coverage: &Coverage,
    classes: &[Class],
    mut covered: std::collections::HashMap<String, Vec<crate::imports::UnresolvedImport>>,
) -> Vec<CoverageGap> {
    coverage
        .gaps
        .iter()
        .zip(classes)
        .map(|(gap, class)| {
            let data = data_of(gap.payload());
            CoverageGap {
                unresolved_imports: covered.remove(gap.fact_id().as_str()).unwrap_or_default(),
                id: gap.fact_id().as_str().to_owned(),
                kind: gap.kind().as_str().to_owned(),
                title: gap.title.clone(),
                source: data.source_module.as_ref().map(|m| m.as_str().to_owned()),
                module: data.module.as_ref().map(|m| m.as_str().to_owned()),
                whole: *class == Class::Whole,
                dispatch: matches!(gap.payload(), GapFact::CollectionGap(_)) && data.dispatch,
                global_read: *class == Class::Effect
                    && data.runtime_hazard
                    && matches!(data.effect, Some(GapEffect::GlobalRead)),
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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
    pub window_kind: Option<WindowKind>,
    /// The linked collector identified an unproved receiver write.
    #[serde(skip)]
    pub own_state_write: bool,
    /// The exact runtime site available for review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_site: Option<archkeel_facts::data::RuntimeSite>,
    /// The measured observation from which the model derives this window.
    pub origin: WindowOrigin,
    #[serde(skip)]
    pub(crate) source_module: Option<String>,
    /// The kind of evidence that keeps this window open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) diagnosis: Option<WindowDiagnosis>,
}

impl Window {
    /// The published diagnosis word for this window, when present.
    pub fn diagnosis_word(&self) -> Option<&'static str> {
        self.diagnosis.map(WindowDiagnosis::as_str)
    }
}

/// The source observation cited by a runtime window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WindowOrigin {
    /// A record in the coverage gap inventory.
    Gap {
        /// The observed record ID.
        id: String,
    },
    /// A dynamic import recorded outside the coverage gap inventory.
    DynamicImport {
        /// The observed record ID.
        id: String,
    },
    /// An indirect call measured by the compiler.
    IndirectCall {
        /// The compiler site within its receipt.
        site: IndirectSite,
    },
    /// A write measured in a script reached from a page.
    PageWrite {
        /// The collector's write ID.
        id: String,
    },
}

/// The window's component assignment in one confirmed contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowComponent<'a> {
    /// A source module has exactly one owner in this model.
    Assigned {
        /// The component declaration ID.
        component_id: &'a str,
        /// The module fact that supports the assignment.
        module_fact_id: &'a str,
        /// The source reference of that module fact.
        evidence: &'a str,
    },
    /// The model cannot assign a unique owner from the observed source.
    Unresolved,
}

pub(crate) fn windows(
    facts: &Facts,
    classes: &[Class],
    observed: &std::collections::HashSet<&str>,
) -> BTreeMap<String, Window> {
    let coverage = facts
        .coverage
        .gaps
        .iter()
        .zip(classes)
        .filter_map(|(gap, class)| {
            (crate::gap_class::nature(gap, *class, observed) == Nature::Window).then_some(gap)
        });
    let dynamic = facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Unknowns(records) => Some(records),
            _ => None,
        })
        .flatten()
        .filter(|gap| matches!(gap.payload(), GapFact::DynamicImportLimit(_)) && has_site(gap));
    let mut windows: BTreeMap<_, _> = coverage
        .map(|gap| {
            window(
                gap,
                WindowOrigin::Gap {
                    id: gap.fact_id().as_str().to_owned(),
                },
            )
        })
        .chain(dynamic.map(|gap| {
            window(
                gap,
                WindowOrigin::DynamicImport {
                    id: gap.fact_id().as_str().to_owned(),
                },
            )
        }))
        .collect();
    for gap in &facts.coverage.gaps {
        if let Some(window) = windows.get_mut(gap.fact_id().as_str()) {
            let data = data_of(gap.payload());
            window.origin = WindowOrigin::Gap {
                id: window.id.clone(),
            };
            if let Some((kind, site)) = data.runtime_site_kind.zip(data.runtime_site.as_ref()) {
                window.window_kind = Some(kind.into());
                window.runtime_site = Some(site.clone());
            }
        }
    }
    if let Some(inventory) = &facts.indirect_calls {
        windows.extend(indirect_windows(inventory));
    }
    windows
}

/// One typed window for each workspace indirect call site of the build receipt. The key is the caller
/// module and the full span for reporting.
fn indirect_windows(inventory: &IndirectCalls) -> impl Iterator<Item = (String, Window)> + '_ {
    inventory.sites.iter().filter_map(|call| {
        let site = &call.site;
        let id = indirect_window_id(site)?;
        let kinds: Vec<_> = call.kinds.iter().map(|kind| format!("{kind:?}")).collect();
        let effect = if call
            .kinds
            .contains(&archkeel_facts::indirect_calls::IndirectKind::CallbackHandover)
        {
            "The caller hands over a callback whose target is unknown"
        } else {
            "A call chooses its callee at run time"
        };
        let cause = format!("{effect} ({}) in {}", kinds.join(", "), site.caller);
        let window = Window {
            id: id.clone(),
            cause,
            action:
                "Replace the indirect call with written structure or approve the exact operation.",
            evidence: Vec::new(),
            file: Some(site.file.clone()),
            line: i64::try_from(site.line).ok(),
            window_kind: call.window_kind.map(WindowKind::from),
            own_state_write: false,
            runtime_site: call.runtime_site.clone(),
            origin: WindowOrigin::IndirectCall { site: site.clone() },
            source_module: call.module.clone(),
            diagnosis: None,
        };
        Some((id, window))
    })
}

/// Include the outgoing edge effects of verified calls in the runtime window read set.
pub(super) fn effects(facts: &Facts, classes: &[Class]) -> Vec<EffectGap> {
    let mut effects = crate::gap_class::effect_gaps(&facts.coverage, classes);
    if let Some(inventory) = &facts.indirect_calls {
        effects.extend(inventory.sites.iter().filter_map(|call| {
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
    indirect_anchor(site).map(|anchor| format!("INDIRECT-{anchor}"))
}

/// The source identity of an indirect call site in the compiler receipt.
pub fn indirect_anchor(site: &IndirectSite) -> Option<String> {
    site.digest()
}

fn window(gap: &Record<GapFact>, origin: WindowOrigin) -> (String, Window) {
    let data = data_of(gap.payload());
    let id = gap.fact_id().as_str().to_owned();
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
        window_kind: data.runtime_site_kind.map(WindowKind::from),
        own_state_write: data.own_state_write,
        runtime_site: data.runtime_site.clone(),
        origin,
        source_module: data
            .source_module
            .as_ref()
            .or_else(|| {
                matches!(gap.payload(), GapFact::SourceResolutionGap(_) | GapFact::CollectionGap(_) | GapFact::ExceptionGap { .. })
                    .then_some(data.module.as_ref())
                    .flatten()
            })
            .map(|module| module.as_str().to_owned()),
        diagnosis: Some(WindowDiagnosis::of(gap.payload())),
    };
    (id, found)
}

/// The evidence behind an open window. It is not a rule input (AD-1900).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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

    /// The published snake_case word for this diagnosis.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RuntimeSelection => "runtime_selection",
            Self::UncheckedFirstHop => "unchecked_first_hop",
        }
    }

    fn of(gap: &GapFact) -> Self {
        match gap {
            GapFact::CollectionGap(data) if data.dispatch && data.runtime_hazard => {
                Self::RuntimeSelection
            }
            GapFact::SourceResolutionGap(_)
            | GapFact::DynamicImportLimit(_)
            | GapFact::ExceptionGap { .. } => Self::RuntimeSelection,
            _ => Self::UncheckedFirstHop,
        }
    }
}
