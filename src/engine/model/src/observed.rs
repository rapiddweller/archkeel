// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the reply says about its own scope beside the coverage gaps of S1 and S2 (slice S4).
//!
//! The scope proof (`proof.rs`) reads these facts. Each one is a cause that the reference engine
//! counts as a coverage failure or a diagnostic, so it can only take a PASS away:
//!
//! - a gap between two modules (`source_module` and a different `module`): the host drops it
//!   only when the contract allows the pair (`check/pair_gaps.py` `drop_allowed_pair_gaps`);
//! - a work tree whose head or state the host could not read
//!   (`check/observation.py` `_add_git_failure`);
//! - a collector runtime outside its declared requirement (`check/runtime.py`
//!   `runtime_diagnostic`, read by `check/observe.py` `observation_diagnostics`);
//! - a dynamic import that the collector could not resolve (`check/evaluation/rule_support.py`
//!   `dynamic_dependency_limits`): it holds back the rules that its source module reaches;
//! - the construct kinds that the collector examines and the resolution features that it has
//!   (`check/evaluation/rules.py` `profile_failures`).

use std::cmp::Ordering;

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::TrojanHorseForm;
use archkeel_facts::envelope::{
    ConstructSupport, Dirty, ExcludedSource, Facts, ProfileLimits, RequirementState,
    ResolutionFeature, Role, Runtime as RuntimeFact, ScopeStates, TargetSource,
};
use archkeel_facts::profile_traits::{AnalysisCapabilities, Layout};
use archkeel_facts::vocab::{Kind, ResolutionDimension};
use archkeel_facts::{GapFact, Section};

use crate::coverage::data_of;
use crate::gap_class::{Class, EffectGap};
impl Observed {
    /// A join can use only the evidence capabilities shared by all contributing parts.
    pub(crate) fn intersect_capabilities(&mut self, other: &Self) {
        if self.analysis.layout != other.analysis.layout {
            self.analysis.layout = Layout::Other;
        }
        if self.profile_limits != other.profile_limits {
            self.profile_limits = None;
        }
        self.git_unknown |= other.git_unknown;
        self.standard_types
            .retain(|name| other.standard_types.contains(name));
        self.constructs
            .retain(|kind| other.constructs.contains(kind));
        self.construct_selectors &= other.construct_selectors;
        self.symbol_feature &= other.symbol_feature;
        self.inventory_complete &= other.inventory_complete;
        self.scope_receipt &= other.scope_receipt;
    }

    /// The analysis capabilities of the collector for these facts.
    pub fn analysis(&self) -> &AnalysisCapabilities {
        &self.analysis
    }

    /// The features that the linked collector supports, when stated.
    pub fn profile_limits(&self) -> Option<ProfileLimits> {
        self.profile_limits
    }

    /// Whether the producer reports a symbol resolution feature.
    pub fn symbol_feature(&self) -> bool {
        self.symbol_feature
    }

    /// The construct kinds that the collector examines.
    pub fn construct_kinds(&self) -> &[String] {
        &self.constructs
    }

    /// Whether the collector reports support for the construct selector inventory.
    pub fn construct_selectors(&self) -> bool {
        self.construct_selectors
    }

    /// Whether the collector could read the repository state.
    pub fn git_unknown(&self) -> bool {
        self.git_unknown
    }

    /// The producer runtime compared with its stated requirement.
    pub fn runtime_requirement(&self) -> Runtime {
        self.runtime
    }

    /// The path, its module name and the owning module of each file without its own module.
    pub fn owned_files(&self) -> &[(String, String, String)] {
        &self.owned_files
    }

    /// The namespace packages the scan records.
    pub fn namespace_packages(&self) -> &[String] {
        &self.namespace_packages
    }

    /// Whether the producer read each selected file.
    pub fn inventory_complete(&self) -> bool {
        self.inventory_complete
    }

    /// The observed unresolved dynamic imports.
    pub fn dynamic_imports(&self) -> &[Dynamic] {
        &self.dynamic_imports
    }

    /// Each gap of this profile that names its effect (AD-564).
    pub fn effects(&self) -> impl Iterator<Item = (&str, &archkeel_facts::data::GapEffect)> {
        self.effect_gaps
            .iter()
            .map(|gap| (gap.id.as_str(), &gap.effect))
    }

    /// Whether each observed site of a pair has no open written route.
    pub fn named_sites(&self) -> &BTreeMap<(String, String), bool> {
        &self.named_sites
    }

    /// Whether the producer states a dependency scope receipt.
    pub fn scope_receipt(&self) -> bool {
        self.scope_receipt
    }

    /// An explicitly incomplete compiler inventory of indirect calls.
    pub fn indirect_inventory_incomplete(&self) -> bool {
        self.rust_indirect_calls
            .as_ref()
            .is_some_and(|inventory| !inventory.complete)
    }

    /// Whether this profile reports page-load observations.
    pub fn has_page_loads(&self) -> bool {
        self.page_loads.is_some()
    }

    /// The gap IDs of unresolved loader sites.
    pub fn runtime_load_gaps(&self) -> &[String] {
        &self.runtime_load_gaps
    }
}

/// The resolution feature after which the reference engine reads symbol-level selectors of one
/// profile (`evaluate_source`: `dependency_symbols=True`). The core does not know the profile,
/// so a reply with it leaves such a selector undecided.
const SYMBOL_FEATURE: ResolutionFeature = ResolutionFeature::ScriptGlobals;

/// How the collector runtime holds against its declared requirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    /// The version satisfies a `>=` requirement of numeric releases.
    Satisfied,
    /// The requirement is absent or the version is below it: a runtime diagnostic.
    Mismatch,
    /// A requirement form or state that the core does not read.
    Unread,
}

/// The scope facts of one reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    /// The linked collector's typed profile statements, absent for a wire reply.
    pub(crate) profile_limits: Option<ProfileLimits>,
    /// The linked collector's stated assumption (AD-540), absent for a wire reply.
    pub(crate) scope_premise: Option<String>,
    /// What the producers could not state. Evidence only: no verdict reads it (AD-4421).
    pub(crate) limitations: crate::limitations::Limitations,
    pub(crate) page_loads: Option<Vec<archkeel_facts::page_load::PageLoad>>,
    pub(crate) rust_indirect_calls: Option<archkeel_facts::indirect_calls::IndirectCalls>,
    pub(crate) excluded_sources: Vec<ExcludedSource>,
    pub(crate) namespace_packages: Vec<String>,
    pub(crate) builtin_modules: Vec<String>,
    /// Each pair's source, target, dispatch flag, two scope proofs and gap identity.
    pub(crate) pair_gaps: Vec<ObservedPairGap>,
    /// Whether every separate site for a pair leaves no written route open.
    pub(crate) named_sites: BTreeMap<(String, String), bool>,
    /// Each gap that states its effect (AD-564).
    pub(crate) effect_gaps: Vec<EffectGap>,
    /// The host could not read the head or the state of the work tree.
    pub(crate) git_unknown: bool,
    /// The runtime check.
    pub(crate) runtime: Runtime,
    /// Each dynamic import limit: its source module (`None` when the record names none) and its
    /// `under_type_checking` flag (`None` when the record has none).
    pub(crate) dynamic_imports: Vec<Dynamic>,
    /// The loader sites that the scan could not decide, before declared reach.
    pub(crate) runtime_load_gaps: Vec<String>,
    /// Class identities supported by this exact library version.
    pub(crate) standard_types: BTreeSet<&'static str>,
    /// The construct kinds that the collector examines (any status but `unsupported`).
    pub(crate) constructs: Vec<String>,
    /// The collector explicitly supports a complete inventory of nominal construct selectors.
    pub(crate) construct_selectors: bool,
    /// The reply has the feature after which one profile reads symbol-level selectors.
    pub(crate) symbol_feature: bool,
    /// The collector read and parsed each selected file, and the selected inputs are the
    /// selected files (`evaluate.py` `_source_inventory_complete`; slice S7).
    pub(crate) inventory_complete: bool,
    pub(crate) scope_states: Option<ScopeStates>,
    /// Fixed capabilities supplied with the checked facts.
    pub(crate) analysis: AnalysisCapabilities,
    /// The host can accept a dependency scope proof from the runtime of the reply (AD-418).
    pub(crate) scope_receipt: bool,
    /// Each file without a module of its own: its path, the module of its path and its owner.
    pub(crate) owned_files: Vec<(String, String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObservedPairGap {
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) dispatch: bool,
    pub(crate) execution: bool,
    pub(crate) no_name_route: bool,
    pub(crate) id: String,
    pub(crate) module_cycle: Option<std::sync::Arc<[String]>>,
}

/// One dynamic import limit of the `unknowns` section (`dynamic_dependency_limits`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dynamic {
    /// The observed gap ID.
    pub id: String,
    /// The module that contains the import, when known.
    pub source: Option<String>,
    pub(crate) type_checking: Option<bool>,
}

impl Dynamic {
    /// True when a rule that leaves out type-only imports does not see this limit. The
    /// reference engine reads the flag of the record; a record without it stops that engine,
    /// so the limit reaches every rule (fail closed).
    pub fn type_only(&self) -> bool {
        self.type_checking == Some(true)
    }
}

/// The scope facts of the facts of a reply.
pub(crate) fn observed(
    facts: &Facts,
    analysis: AnalysisCapabilities,
    classes: &[Class],
    live_target: Option<TargetSource>,
) -> Observed {
    let unknowns = || {
        facts
            .sections
            .iter()
            .filter_map(|section| match section {
                Section::Unknowns(records) => Some(records),
                _ => None,
            })
            .flatten()
    };
    let dynamic_imports = unknowns()
        .filter_map(|record| match record.payload() {
            GapFact::DynamicImportLimit(data) => Some(Dynamic {
                id: record.fact_id().as_str().to_owned(),
                source: data.source_module.as_ref().map(|m| m.as_str().to_owned()),
                type_checking: data.under_type_checking,
            }),
            // `dynamic_dependency_limits` reads no other kind of the `unknowns` section.
            GapFact::CollectionGap(_)
            | GapFact::SourceResolutionGap(_)
            | GapFact::PrivateAttributeAccessLimit(_)
            | GapFact::ExceptionGap { .. } => None,
        })
        .collect();
    Observed {
        standard_types: archkeel_facts::pinned_types(&facts.validation.standard_library)
            .into_iter()
            .collect(),
        profile_limits: facts.profile_limits,
        named_sites: named_sites(unknowns().map(|gap| gap.payload())),
        scope_premise: facts.scope_premise.clone(),
        limitations: crate::limitations::Limitations::of(facts),
        page_loads: facts.page_loads.clone(),
        rust_indirect_calls: facts.indirect_calls.clone(),
        excluded_sources: facts.excluded_sources.clone(),
        namespace_packages: facts.namespace_packages.clone(),
        builtin_modules: facts.builtin_modules.clone(),
        pair_gaps: pair_gaps(facts, classes),
        effect_gaps: crate::gaps::effects(facts, classes),
        git_unknown: facts.source.git_head == "unknown"
            || matches!(facts.source.dirty, Dirty::Unknown(_)),
        runtime: reply_runtime(&facts.runtime, live_target),
        dynamic_imports,
        runtime_load_gaps: facts
            .coverage
            .gaps
            .iter()
            .filter(|gap| {
                matches!(
                    data_of(gap.payload())
                        .trojan_horse
                        .as_ref()
                        .and_then(|site| site.form),
                    Some(TrojanHorseForm::Loader | TrojanHorseForm::DunderImport)
                )
            })
            .map(|gap| gap.fact_id().as_str().to_owned())
            .collect(),
        constructs: facts
            .capabilities
            .constructs
            .iter()
            .filter(|entry| entry.status != ConstructSupport::Unsupported)
            .map(|entry| entry.name.clone())
            .collect(),
        construct_selectors: construct_selectors(facts),
        symbol_feature: facts
            .capabilities
            .resolution_features
            .iter()
            .any(|feature| ResolutionFeature::parse(feature) == Some(SYMBOL_FEATURE)),
        inventory_complete: inventory_complete(facts),
        scope_states: facts.coverage.scope_states,
        analysis,
        scope_receipt: facts.runtime.carries_scope_proof(),
        owned_files: facts
            .owned_files
            .iter()
            .map(|file| {
                let module = file.module.as_str().to_owned();
                (
                    file.rel_path.clone(),
                    module,
                    file.owner.as_str().to_owned(),
                )
            })
            .collect(),
    }
}

fn pair_gaps(facts: &Facts, classes: &[Class]) -> Vec<ObservedPairGap> {
    // A gap between two modules that states an effect is not a pair gap (`gap_class::Class`).
    facts
        .coverage
        .gaps
        .iter()
        .zip(classes)
        .filter(|(_, class)| **class == Class::Pair)
        .filter_map(|(gap, _)| {
            let data = data_of(gap.payload());
            Some(ObservedPairGap {
                source: data.source_module.as_ref()?.as_str().to_owned(),
                target: data.module.as_ref()?.as_str().to_owned(),
                dispatch: data.dispatch,
                execution: execution_only(gap.payload()),
                no_name_route: data.no_name_route,
                id: gap.fact_id().as_str().to_owned(),
                module_cycle: None,
            })
        })
        .collect()
}

fn named_sites<'a>(gaps: impl Iterator<Item = &'a GapFact>) -> BTreeMap<(String, String), bool> {
    gaps.filter_map(|gap| {
        let GapFact::SourceResolutionGap(data) = gap else {
            return None;
        };
        if data.resolution_dimension != Some(ResolutionDimension::Imports) {
            return None;
        }
        let (source, target) = (data.source_module.as_ref()?, data.module.as_ref()?);
        (source != target).then(|| {
            (
                (source.as_str().to_owned(), target.as_str().to_owned()),
                data.no_name_route,
            )
        })
    })
    .fold(BTreeMap::new(), |mut pairs, (pair, name_free)| {
        pairs
            .entry(pair)
            .and_modify(|all| *all &= name_free)
            .or_insert(name_free);
        pairs
    })
}

fn construct_selectors(facts: &Facts) -> bool {
    Kind::ConstructSelector.construct().is_some_and(|name| {
        facts
            .capabilities
            .constructs
            .iter()
            .any(|entry| entry.name == name && entry.status == ConstructSupport::Supported)
    })
}

// A wire marker alone cannot prove that the live collector made this claim.
fn execution_only(gap: &GapFact) -> bool {
    matches!(gap, GapFact::CollectionGap(data)
        if data.dispatch && data.resolution_dimension == Some(ResolutionDimension::RuntimeEffects))
}

/// A verified live target from configuration or defaults needs no comparison against an absent
/// project requirement. The target source in a saved reply cannot grant this exception.
fn reply_runtime(reported: &RuntimeFact, live_target: Option<TargetSource>) -> Runtime {
    match (reported, live_target) {
        (
            RuntimeFact {
                required: None,
                requirement_state:
                    RequirementState::MetadataMissing | RequirementState::RequirementMissing,
                ..
            },
            Some(TargetSource::Config | TargetSource::Default),
        ) if release(&reported.version).is_some() => Runtime::Satisfied,
        _ => runtime(reported),
    }
}

/// `_source_inventory_complete`: the selected files are not empty, they are the paths of the
/// selected inputs, and the collector read and parsed each of them.
pub(crate) fn inventory_complete(facts: &Facts) -> bool {
    let coverage = &facts.coverage;
    let selected: BTreeSet<&str> = coverage.selected_files.iter().map(String::as_str).collect();
    let inputs: BTreeSet<&str> = facts
        .inputs
        .iter()
        .filter(|input| input.role == Role::Selected)
        .map(|input| input.path.as_str())
        .collect();
    let count = selected.len() as u64;
    !selected.is_empty()
        && selected == inputs
        && coverage.files_read == count
        && coverage.files_parsed == count
}

/// The runtime check of `runtime_diagnostic` for the forms that the core reads: a declared
/// requirement of clauses `>=X` and `<X`, joined by commas, and a version, all numeric releases
/// (AD-472: a caret requirement `^3.9` is written as `>=3.9,<4.0`). A missing requirement is a
/// mismatch in the reference engine for every runtime; each other form is not read, so it gives
/// no PASS.
pub(crate) fn runtime(runtime: &RuntimeFact) -> Runtime {
    if runtime.requirement_state != RequirementState::Declared {
        return Runtime::Unread;
    }
    let Some(required) = &runtime.required else {
        return Runtime::Mismatch;
    };
    let Some(version) = release(&runtime.version) else {
        return Runtime::Unread;
    };
    let mut found = Runtime::Satisfied;
    for clause in required.split(',').map(str::trim) {
        let (bound, wanted) = match clause.strip_prefix(">=") {
            Some(bound) => (bound, [Ordering::Greater, Ordering::Equal]),
            // `<=X` leaves `=X`, which is no release: the clause stays unread.
            None => match clause.strip_prefix('<') {
                Some(bound) => (bound, [Ordering::Less, Ordering::Less]),
                None => return Runtime::Unread,
            },
        };
        let Some(bound) = release(bound.trim()) else {
            return Runtime::Unread;
        };
        if !wanted.contains(&compare(&version, &bound)) {
            found = Runtime::Mismatch;
        }
    }
    found
}

/// The parts of a numeric release (`1.97.0`), without leading zeros, or `None`.
fn release(text: &str) -> Option<Vec<&str>> {
    text.split('.')
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| part.trim_start_matches('0'))
        })
        .collect()
}

/// PEP 440 release order: part by part, a missing part is zero.
fn compare(left: &[&str], right: &[&str]) -> Ordering {
    let length = left.len().max(right.len());
    for index in 0..length {
        let a = left.get(index).copied().unwrap_or("");
        let b = right.get(index).copied().unwrap_or("");
        let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

#[cfg(test)]
#[path = "../tests/unit/observed_tests.rs"]
mod tests;
