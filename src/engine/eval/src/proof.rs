// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts behind the scope proof (slice S4, AD-378).
//!
//! The reference engine passes a rule only when the observation is complete
//! (`ir/coverage.py` `observation_complete`, `ir/decisions.py` `_rule_scope_complete`), the rule
//! has its receipt and the rule has no undecided position (`ir/decisions.py` `_rule_status`).
//! The observation is complete when the coverage records no failure and the run has no
//! diagnostic. Eval records each cause here, one time per model:
//!
//! 1. what the reply proves not seen (`coverage.rs`, slices S1 and S2);
//! 2. a gap between two modules that the contract does not allow (`pair_gaps.rs`): since slice
//!    S7 it holds only the rules that it can change, so it is not part of this state;
//! 3. a work tree that the host could not read, a runtime outside its requirement, a reply of an
//!    external collector (`observation_diagnostics`, AD-344);
//! 4. the layer metadata of `layer_order` (`limits.rs`); since AD-644 a profile limit is not part
//!    of this state: `hold_rule` holds each rule that reads the limited part, and `hold_run`
//!    holds the run with the limits that no rule reads;
//! 5. the subject check of every rule (`subjects.rs`).
//!
//! A cause that holds in every profile is `Cause` (a fact: the reference engine gives UNKNOWN). A
//! cause that the core cannot read is `Part` (a named gap: the reference engine can give PASS).
//! A fact comes first. The dependency scope cause of AD-418 holds a rule when the core cannot
//! replay the former host proof; it does not claim that the former host gave UNKNOWN.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{Component, Contract, Rule};

use crate::limits::{self, Limit};
use crate::subjects::{self, Names, Subjects};
use archkeel_model::{claims, Cause, Graph, Model, Part, Producer, Reason, RuntimeObservation};

pub(crate) struct Scope {
    pub(crate) component_cycles: std::cell::OnceCell<Vec<archkeel_model::ComponentCycle>>,
    pub(crate) holds: Vec<Reason>,
    pub(crate) unread: Vec<Part>,
    contract_holds: Vec<Reason>,
    missing_observations: BTreeMap<String, Cause>,
    pub(crate) binding_holds: Vec<Reason>,
    callbacks: BTreeMap<String, BTreeSet<String>>,
    pub(crate) outside_effects: BTreeSet<String>,
    pub(crate) browser_reads: BTreeSet<String>,
}

impl Scope {
    pub(crate) fn of(model: &Model) -> Self {
        state_with(model, model.graph())
    }

    /// Only the separate acceptance check can establish complete runtime coverage.
    pub(crate) fn record_inventory(&mut self, model: &Model, complete: bool) {
        if !complete {
            return;
        }
        for gap in model.graph().coverage_gaps() {
            let Some(window) = model.window(&gap.id) else {
                continue;
            };
            if gap.source.is_some() || gap.evidence != window.evidence {
                continue;
            }
            let (Some(module), [site], Some(_)) = (
                &gap.module,
                window.evidence.as_slice(),
                &window.runtime_site,
            ) else {
                continue;
            };
            use archkeel_facts::data::RuntimeSiteKind;
            match window.window_kind {
                Some(RuntimeSiteKind::RustDispatch) => {
                    self.callbacks
                        .entry(module.clone())
                        .or_default()
                        .insert(site.clone());
                }
                Some(RuntimeSiteKind::TypescriptRuntime)
                    if archkeel_model::owner_of(model, module).is_some() =>
                {
                    self.browser_reads.insert(gap.id.clone());
                }
                _ => {}
            }
        }
    }

    pub(crate) fn measured_callback(
        &self,
        model: &Model,
        cause: archkeel_facts::door::UnresolvedCause,
        site: &archkeel_model::Import,
    ) -> bool {
        let [evidence] = site.evidence() else {
            return false;
        };
        use archkeel_facts::door::UnresolvedCause;
        matches!(
            cause,
            UnresolvedCause::WindowedCallback | UnresolvedCause::WindowedField
        ) && archkeel_model::owner_of(model, site.source_module()).is_some()
            && self
                .callbacks
                .get(site.source_module())
                .is_some_and(|ids| ids.contains(evidence))
    }

    pub(crate) fn rule_holds(&self, layout: bool) -> impl Iterator<Item = &Reason> {
        self.holds.iter().filter(move |reason| match reason {
            Reason::NotComplete(Cause::PairGaps(_)) => false,
            Reason::Incomplete(archkeel_model::Incomplete::UnknownImports(_)) => !layout,
            _ => true,
        })
    }

    /// Layout-scoped holds across all profiles (used by built-in rules).
    pub(crate) fn layout_holds(&self, model: &Model) -> Vec<Reason> {
        let mut holds = Vec::new();
        let mut unread = Vec::new();
        for evidence in model.graph().evidence_all() {
            append_profile_holds(model.contract(), evidence, false, &mut holds, &mut unread);
        }
        for reason in &self.contract_holds {
            push_unique(&mut holds, reason.clone());
        }
        for part in unread {
            holds.push(part.into());
        }
        holds
    }

    /// Observation holds for `rule`, scoped to the profile(s) in `limits::rule_evidence`.
    pub(crate) fn rule_state(
        &self,
        model: &Model,
        rule: &Rule,
        reads_edges_or_code: bool,
    ) -> (Vec<Reason>, Vec<Part>) {
        let complete_written_doors = model
            .graph()
            .written_doors()
            .is_some_and(|doors| doors.complete() && doors.unavailable().is_none());
        let written_doors_rule =
            matches!(rule, Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_))
                && model.graph().written_doors().is_some();
        let (mut holds, unread) = if !model.graph().is_mixed()
            && !matches!(rule, Rule::LayerOrder(_))
            && !complete_written_doors
            && !written_doors_rule
        {
            (
                self.rule_holds(!reads_edges_or_code).cloned().collect(),
                self.unread.clone(),
            )
        } else {
            collect_rule_state(model, rule, reads_edges_or_code, &self.contract_holds)
        };
        let id = archkeel_contract::head_of(rule).id().as_text();
        if let Some(cause) = self.missing_observations.get(id) {
            holds.push(cause.clone().into());
        }
        (holds, unread)
    }
}

fn push_unique<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
    }
}

fn append_profile_holds(
    contract: &Contract,
    evidence: &Graph,
    include_unknown_imports: bool,
    holds: &mut Vec<Reason>,
    unread: &mut Vec<Part>,
) {
    let (ev_holds, ev_unread) = profile_state(contract, evidence);
    let written_doors_authoritative = evidence
        .written_doors()
        .is_some_and(|doors| doors.complete() && doors.unavailable().is_none());
    for reason in ev_holds {
        let unknown_imports = matches!(
            reason,
            Reason::Incomplete(archkeel_model::Incomplete::UnknownImports(_))
        );
        if include_unknown_imports || !unknown_imports {
            push_unique(holds, reason);
        }
    }
    if written_doors_authoritative && !evidence.observed().inventory_complete() {
        push_unique(
            holds,
            Cause::Receipt("the collector did not read and parse each selected file").into(),
        );
    }
    for part in ev_unread {
        push_unique(unread, part);
    }
}

fn collect_rule_state(
    model: &Model,
    rule: &Rule,
    reads_edges_or_code: bool,
    contract_holds: &[Reason],
) -> (Vec<Reason>, Vec<Part>) {
    let contract = model.contract();
    let mut holds = Vec::new();
    let mut unread = Vec::new();
    for evidence in limits::rule_evidence(model, rule) {
        append_profile_holds(
            contract,
            evidence,
            reads_edges_or_code,
            &mut holds,
            &mut unread,
        );
    }
    for reason in contract_holds {
        push_unique(&mut holds, reason.clone());
    }
    (holds, unread)
}

fn profile_state(contract: &Contract, graph: &Graph) -> (Vec<Reason>, Vec<Part>) {
    let mut holds = Vec::new();
    let mut unread = Vec::new();
    holds.extend(graph.incomplete().iter().copied().map(Reason::Incomplete));
    if graph.observed().git_unknown() {
        holds.push(Cause::WorkTree.into());
    }
    match graph.observed().runtime_requirement() {
        RuntimeObservation::Mismatch => holds.push(Cause::Runtime.into()),
        RuntimeObservation::Unread => unread.push(Part::RuntimeRequirement),
        RuntimeObservation::Satisfied => {}
    }
    if graph.settings().producer() != Producer::Trusted {
        holds.push(Cause::Producer.into());
    }
    holds.extend(split_owner(contract.components(), graph));
    (holds, unread)
}

fn state_with(model: &Model, graph: &Graph) -> Scope {
    let contract = model.contract();
    let (mut holds, unread) = profile_state(contract, graph);
    let languages = component_languages(model, graph);
    let standard = |component: &str, root: &str| match languages.get(component) {
        Some(modules) => modules.iter().all(|module| {
            graph
                .library(module, root)
                .is_some_and(|library| library.standard())
        }),
        // No observed module: the standard library of one profile; a system of several has none in common.
        None => !graph.is_mixed() && graph.settings().standard(root),
    };
    let foreign = outside_namespace(contract, graph.settings(), &standard);
    let mut contract_holds = foreign.modules;
    let missing_observations = rule_failures(contract, model, &mut contract_holds);
    holds.extend(contract_holds.iter().cloned());
    Scope {
        component_cycles: Default::default(),
        holds,
        unread,
        contract_holds,
        missing_observations,
        binding_holds: foreign.bindings,
        callbacks: BTreeMap::new(),
        outside_effects: BTreeSet::new(),
        browser_reads: BTreeSet::new(),
    }
}

/// For each component, one owned module of each profile that it holds (#3055). The owners include
/// the claims by directory, which the contract alone does not list.
fn component_languages<'m>(model: &'m Model, graph: &'m Graph) -> BTreeMap<&'m str, Vec<&'m str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, owner) in model.module_owners() {
        let Some(component) = model.component_by_id(owner) else {
            continue;
        };
        let modules = found.entry(component.id().as_text()).or_default();
        if !modules
            .iter()
            .any(|seen| graph.profile_of(seen) == graph.profile_of(name))
        {
            modules.push(name);
        }
    }
    found
}

/// Each file without a module of its own whose path module and owner module have other
/// claiming components (AD-468). A rule reads the facts of such a file as facts of its owner, so
/// a rule of the component of its path would miss them: the scope is not complete.
fn split_owner(components: &[Component], graph: &Graph) -> Vec<Reason> {
    let claimants = |module: &str| -> Vec<&str> {
        components
            .iter()
            .filter(|component| claims(component, module))
            .map(|component| component.id().as_text())
            .collect()
    };
    graph
        .observed()
        .owned_files()
        .iter()
        .filter(|(_, module, owner)| claimants(module) != claimants(owner))
        .map(|(path, _, _)| Cause::OwnedFileOwner(path.clone()).into())
        .collect()
}

/// The names that the subject check of one contract reads: the source subjects (the domain of a
/// mount, or every module) and the target subjects (every module), each with the planned modules
/// of the components (`rule_subject_failures`).
fn names(model: &Model) -> Names<'_> {
    let graph = model.graph();
    let planned = || subjects::planned(model.contract().components());
    let targets = graph
        .module_rows()
        .map(|(_, module)| module.name())
        .chain(planned())
        .collect();
    let subjects: Vec<&str> = graph
        .module_rows()
        .map(|(_, module)| module.name())
        .chain(planned())
        .collect();
    let builtins = subjects
        .iter()
        .filter_map(|module| Some((*module, graph.evidence_of(module)?.builtins())))
        .collect();
    Names {
        subjects,
        targets,
        builtins,
        symbols: graph.constructs().symbols().collect(),
    }
}

/// The holds of one rule by its profile limits (AD-644, `limits::rule_limit`), then by a feature
/// that the collector states as unsupported and that the rule reads (AD-500). `Scope::complete`
/// reads it after the state of the scope.
pub(crate) fn hold_rule(
    model: &Model,
    rule: &Rule,
    holds: &mut Vec<Reason>,
    unread: &mut Vec<Part>,
) {
    for limit in limits::rule_limit(model, rule) {
        hold(limit, holds, unread);
    }
    holds.extend(
        limits::stated_holds(model, rule)
            .into_iter()
            .map(|subject| Cause::ProfileLimit(subject).into()),
    );
}

/// The holds of the run by the profile limits that no rule reads (AD-644, `limits::run_limits`).
pub(crate) fn hold_run(model: &Model, holds: &mut Vec<Reason>, unread: &mut Vec<Part>) {
    for limit in limits::run_limits(model) {
        hold(limit, holds, unread);
    }
}

/// A limit of every admitted profile is a fact (`Cause::ProfileLimit`); a limit of some
/// profiles is a named part. Report it after observed causes.
fn hold(limit: Limit, holds: &mut Vec<Reason>, unread: &mut Vec<Part>) {
    match limit {
        Limit::Certain(subject) => holds.push(Cause::ProfileLimit(subject).into()),
        Limit::Unread(subject) => unread.push(Part::ProfileLimit(subject)),
    }
}

#[derive(Default)]
pub(crate) struct Foreign {
    pub(crate) modules: Vec<Reason>,
    pub(crate) bindings: Vec<Reason>,
}

/// Keep the origin of each reference: one module can supply both a type and an operation.
/// `standard(component, root)`: `root` is standard for the language of the component that owns the binding.
pub(crate) fn outside_namespace(
    contract: &Contract,
    settings: &archkeel_model::Settings,
    standard: &dyn Fn(&str, &str) -> bool,
) -> Foreign {
    let mut foreign = Foreign::default();
    let record = |entry: &str, holds: &mut Vec<Reason>| {
        let module = entry.split(':').next().unwrap_or(entry);
        if !settings.in_namespace(module) {
            holds.push(Cause::OutsideNamespace(module.to_owned()).into());
        }
    };
    let standard_binding = |owner: &str, entry: &str| {
        entry
            .split_once(':')
            .is_some_and(|(module, _)| standard(owner, module.split('.').next().unwrap_or(module)))
    };
    let mut type_counts = BTreeMap::new();
    for ty in contract.declared_types().iter().filter(|ty| {
        ty.lifecycle.is_none() && ty.kind != archkeel_contract::DeclaredTypeKind::External
    }) {
        if let Some(binding) = ty.binding.as_deref() {
            *type_counts
                .entry(ty.component.as_str())
                .or_insert_with(BTreeMap::new)
                .entry(binding)
                .or_insert(0_u32) += 1;
        }
    }
    let mut binding = |owner: &str, entry: &str| {
        if !standard_binding(owner, entry) {
            record(entry, &mut foreign.bindings);
        }
    };
    for component in contract.components() {
        for module in component.exact_modules() {
            record(module.as_text(), &mut foreign.modules);
        }
        let mut types = type_counts
            .remove(component.id().as_text())
            .unwrap_or_default();
        for selector in component.public().iter().flatten() {
            let entry = selector.as_text();
            // Only the occurrences contributed by types are binding holds.
            if let Some(count) = types.get_mut(entry).filter(|count| **count > 0) {
                *count -= 1;
                binding(component.id().as_text(), entry);
            } else {
                record(entry, &mut foreign.modules);
            }
        }
        for planned in component.planned().iter().flatten() {
            record(planned.as_text(), &mut foreign.modules);
        }
        for required in component.requires().iter().flatten() {
            for entry in required.through() {
                record(entry.as_text(), &mut foreign.modules);
            }
            for entry in required.type_bindings() {
                binding(required.component().as_text(), entry);
            }
        }
    }
    foreign
}

/// The rule failures of one contract, `rule_subject_failures`. Layer metadata gaps belong to each
/// `layer_order` rule's own receipt (`scope_receipt.rs`) so they do not hold unrelated rules.
/// A side that the same selector finds once the named excluded modules join lies only in sources
/// that the scan leaves out; the verdict stays the same, only the cause names it.
fn rule_failures(
    contract: &Contract,
    model: &Model,
    holds: &mut Vec<Reason>,
) -> BTreeMap<String, Cause> {
    let names = names(model);
    let left_out = model
        .excluded_sources()
        .iter()
        .filter_map(|source| source.module.as_ref().map(|module| module.as_str()));
    let with_excluded = names.with_excluded(left_out);
    let mut missing = BTreeMap::new();
    for rule in contract.rules() {
        let id = archkeel_contract::head_of(rule).id().as_text();
        if subjects::check(rule, &names) == Subjects::Missing {
            let cause = if subjects::check(rule, &with_excluded) == Subjects::Found {
                Cause::ExcludedSubjectsOnly(id.to_owned())
            } else {
                Cause::NoRuleSubjects(id.to_owned())
            };
            if archkeel_contract::is_binding(rule) {
                holds.push(cause.into());
            } else {
                missing.insert(id.to_owned(), cause);
            }
        }
    }
    missing
}

#[cfg(test)]
#[path = "../tests/unit/proof_tests.rs"]
mod tests;
