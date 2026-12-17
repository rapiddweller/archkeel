// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The class of each gap and the facts that a gap with an effect leaves unknown (AD-564).
//!
//! A collector can state what one gap leaves unknown (`GapEffect`). A gap without a statement
//! leaves the whole scope unknown, as before. This file gives each gap its class one time, when
//! the graph reads the reply. It reads no contract: `gap_effects.rs` gives the rules that a gap
//! with an effect holds.
//!
//! A resolution gap (`source_resolution_gap`) that states no effect is an unresolved or unproven
//! edge. The collector writes the file, the module and its place in the layout of the scan before
//! it resolves anything, so such a gap leaves the code of each module unknown and leaves `L` known:
//! it holds every rule that reads an edge or code, and not a rule that reads only `L`
//! (`root_layout`, `complete_assignment`). The kind decides this, never a reason text. A collection
//! gap (a file that is unread, unparsed or not in the reply) and a gap of any other kind keeps the
//! whole scope unknown.
//!
//! Each doubt goes to the wider class, so a statement can only make a verdict less certain: a
//! gap with an effect that names no module, or a module that the reply does not have, or that
//! also has the form of a gap between two modules, leaves the whole scope unknown.

use std::collections::HashSet;
use std::fmt;

use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::Coverage;
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record};

use crate::coverage::{data_of, is_pair};

/// How much one gap leaves unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// The whole scope: no rule has a scope proof.
    Whole,
    /// The edge between two modules (AD-357): `pair_gaps.rs` gives the rules that it holds.
    Pair,
    /// The stated effect: `held` gives the rules that it holds.
    Effect,
}

/// A window separates from the door proof only when the observation states a runtime effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nature {
    Window,
    MissingInput,
}

pub(crate) fn nature(gap: &Record<GapFact>, class: Class, observed: &HashSet<&str>) -> Nature {
    if !has_site(gap) {
        return Nature::MissingInput;
    }
    let data = data_of(gap.payload());
    if data.window_inventory_incomplete {
        return Nature::MissingInput;
    }
    let runtime = data.resolution_dimension == Some(ResolutionDimension::RuntimeEffects);
    let window = match (gap.payload(), class) {
        (GapFact::CollectionGap(_), Class::Pair) => {
            runtime
                && data.dispatch
                && data
                    .source_module
                    .as_ref()
                    .is_some_and(|name| observed.contains(name.as_str()))
                && data
                    .module
                    .as_ref()
                    .is_some_and(|name| observed.contains(name.as_str()))
        }
        (GapFact::CollectionGap(_), Class::Effect) => {
            data.runtime_hazard
                && data.runtime_site_kind
                    == Some(archkeel_facts::data::RuntimeSiteKind::RustDispatch)
                && data.runtime_site.is_some()
                && gap.evidence_ids.len() == 1
                && data.source_module.is_none()
                && matches!(&data.effect, Some(GapEffect::Edges { sources })
                    if matches!(sources.as_slice(), [source] if Some(source) == data.module.as_ref()))
        }
        (GapFact::SourceResolutionGap(_), Class::Effect) => {
            !matches!(data.effect, Some(GapEffect::Layout { .. }))
                && (runtime
                    || data.runtime_hazard
                    || data.import_system
                    || data
                        .trojan_horse
                        .as_ref()
                        .is_some_and(|site| site.form.is_some()))
        }
        (GapFact::DynamicImportLimit(_), Class::Effect) => true,
        (GapFact::ExceptionGap { .. }, Class::Effect) => data.runtime_hazard,
        _ => false,
    };
    if window {
        Nature::Window
    } else {
        Nature::MissingInput
    }
}

pub(crate) fn has_site(gap: &Record<GapFact>) -> bool {
    !gap.evidence_ids.is_empty() || data_of(gap.payload()).file.is_some()
}

/// The class of each gap of the coverage, in the order of the reply.
pub(crate) fn classes(coverage: &Coverage, modules: &HashSet<&str>) -> Vec<Class> {
    coverage
        .gaps
        .iter()
        .map(|gap| {
            if matches!(data_of(gap.payload()).effect, Some(GapEffect::GlobalRead))
                && gap.evidence_ids.is_empty()
            {
                Class::Whole
            } else {
                class(gap.payload(), modules)
            }
        })
        .collect()
}

fn class(gap: &GapFact, known_modules: &HashSet<&str>) -> Class {
    let data = data_of(gap);
    let pair = is_pair(data);
    let Some(effect) = effect_of(gap) else {
        return if pair { Class::Pair } else { Class::Whole };
    };
    let modules = match &effect {
        GapEffect::Edges { sources: names }
        | GapEffect::Modules { modules: names }
        | GapEffect::Symbols { modules: names }
        | GapEffect::Layout { modules: names } => Some(names.as_slice()),
        GapEffect::GlobalRead => {
            if !matches!(gap, GapFact::SourceResolutionGap(_))
                || data.resolution_dimension != Some(ResolutionDimension::Imports)
                || (data.runtime_hazard
                    && (data.runtime_site.is_none()
                        || data.runtime_site_kind
                            != Some(archkeel_facts::data::RuntimeSiteKind::TypescriptRuntime)))
                || data.window_inventory_incomplete
            {
                return Class::Whole;
            }
            Some(data.module.as_slice())
        }
        GapEffect::EveryModule => None,
    };
    let named = modules.is_none_or(|names| {
        !names.is_empty()
            && names
                .iter()
                .all(|name| known_modules.contains(name.as_str()))
    });
    if named && !pair {
        Class::Effect
    } else {
        Class::Whole
    }
}

/// The effect of a gap: the stated one, or for a resolution gap that is no pair gap and states none,
/// the code of every module (`L` stays known).
pub(crate) fn effect_of(gap: &GapFact) -> Option<GapEffect> {
    let data = data_of(gap);
    let resolution = matches!(gap, GapFact::SourceResolutionGap(_));
    data.effect
        .clone()
        .or_else(|| (resolution && !is_pair(data)).then_some(GapEffect::EveryModule))
}

/// One gap with an effect: its id and its effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EffectGap {
    pub(crate) id: String,
    pub(crate) effect: GapEffect,
}

/// The gaps with an effect, in the order of the reply.
pub(crate) fn effect_gaps(coverage: &Coverage, classes: &[Class]) -> Vec<EffectGap> {
    coverage
        .gaps
        .iter()
        .zip(classes)
        .filter(|(_, class)| **class == Class::Effect)
        .filter_map(|(gap, _)| {
            Some(EffectGap {
                id: gap.fact_id().as_str().to_owned(),
                effect: effect_of(gap.payload())?,
            })
        })
        .collect()
}

/// Facts that a gap leaves unknown and that a rule reads.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doubt {
    /// The import edges that leave this module.
    Edges(String),
    /// The code of this module: its import edges, its members and its constructs.
    Code(String),
    /// The code of every module.
    EveryModule,
    /// A global read whose runtime target is unknown.
    GlobalRead,
    /// The symbol records of this module.
    Symbols(String),
    /// The file and the place in the layout of this module.
    Layout(String),
    /// A runtime loader site has no proven fixed target.
    RuntimeLoad,
    /// The effect of running a site has no approved bound.
    RuntimeEffect,
    /// A runtime window may be missing from the inventory.
    WindowInventory,
}

impl Doubt {
    /// The stable word of the doubt: it holds no gap id and no position (AD-546).
    pub fn word(&self) -> String {
        match self.parts() {
            (word, _, Some(module)) => format!("{word}: {module}"),
            (word, _, None) => word.to_owned(),
        }
    }

    /// The word, the text and the module of the doubt: one table for `word` and `Display`.
    fn parts(&self) -> (&'static str, &'static str, Option<&str>) {
        match self {
            Doubt::Edges(module) => ("edges", "the import edges of", Some(module)),
            Doubt::Code(module) => ("modules", "the code of", Some(module)),
            Doubt::GlobalRead => ("global_read", "the runtime target of a global read", None),
            Doubt::EveryModule => ("every_module", "the code of every module", None),
            Doubt::Symbols(module) => ("symbols", "the symbol records of", Some(module)),
            Doubt::Layout(module) => ("layout", "the file and the layout of", Some(module)),
            Doubt::RuntimeLoad => ("runtime_load", "the target of a runtime loader", None),
            Doubt::RuntimeEffect => ("runtime_effect", "the effects of open windows", None),
            Doubt::WindowInventory => ("window_inventory", "the runtime window inventory", None),
        }
    }
}

impl fmt::Display for Doubt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.parts() {
            (_, text, Some(module)) => write!(formatter, "{text} {module}"),
            (_, text, None) => formatter.write_str(text),
        }
    }
}

/// The gaps with an effect that hold a rule or the run: their ids, in the order of the reply,
/// and the facts that they leave unknown, sorted and distinct. It is a reason, not a proof: it
/// can only make a rule UNKNOWN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scoped {
    ids: Vec<String>,
    doubts: Vec<Doubt>,
}

impl Scoped {
    /// The id of each gap that holds the rule.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// The facts that the gaps leave unknown and that the rule reads.
    pub fn doubts(&self) -> &[Doubt] {
        &self.doubts
    }
}

impl Scoped {
    /// The gaps `ids` and the facts `doubts` that they leave unknown, or `None` for no gap.
    pub fn of(ids: Vec<String>, doubts: Vec<Doubt>) -> Option<Scoped> {
        (!ids.is_empty()).then_some(Scoped { ids, doubts })
    }

    /// `{count} gaps leave unknown what the rule reads: ...` (`1 gap leaves` for one) with at most
    /// `limit` doubts, and
    /// the number of the doubts that it does not show.
    pub(crate) fn write(&self, formatter: &mut fmt::Formatter<'_>, limit: usize) -> fmt::Result {
        let shown: Vec<String> = self
            .doubts
            .iter()
            .take(limit)
            .map(Doubt::to_string)
            .collect();
        let count = match self.ids.len() {
            1 => "1 gap leaves".to_owned(),
            many => format!("{many} gaps leave"),
        };
        write!(
            formatter,
            "{count} unknown what the rule reads: {}",
            shown.join(", ")
        )?;
        match self.doubts.len() - shown.len() {
            0 => Ok(()),
            more => write!(formatter, " and {more} more"),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/gap_class_tests.rs"]
mod tests;
