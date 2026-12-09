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

use archkeel_contract::{Component, Contract, Rule};

use crate::limits::{self, Limit};
use crate::subjects::{self, Names, Subjects};
use archkeel_model::{
    claims, in_scope, Cause, Graph, Model, ModelTree, Part, Producer, Reason, RuntimeObservation,
};

pub(crate) struct Scope {
    pub(crate) holds: Vec<Reason>,
    pub(crate) unread: Vec<Part>,
    contract_holds: Vec<Reason>,
}

impl Scope {
    pub(crate) fn of(model: &Model, tree: Option<&ModelTree>) -> Self {
        let observed = tree.map_or_else(|| model.graph(), ModelTree::observed_graph);
        state_with(model, observed)
    }

    pub(crate) fn rule_holds(&self, layout: bool) -> impl Iterator<Item = &Reason> {
        self.holds.iter().filter(move |reason| match reason {
            Reason::NotComplete(Cause::PairGaps(_)) => false,
            Reason::Incomplete(archkeel_model::Incomplete::UnknownImports(_)) => !layout,
            _ => true,
        })
    }

    /// Observation holds for `rule`, scoped to the profile(s) in `limits::rule_evidence`.
    pub(crate) fn rule_state(
        &self,
        model: &Model,
        rule: &Rule,
        reads_edges_or_code: bool,
    ) -> (Vec<Reason>, Vec<Part>) {
        let written_doors_rule = limits::written_doors_supersede_syntax(rule, model.graph());
        if !model.graph().is_mixed() && !matches!(rule, Rule::LayerOrder(_)) && !written_doors_rule
        {
            return (
                self.rule_holds(!reads_edges_or_code).cloned().collect(),
                self.unread.clone(),
            );
        }
        collect_rule_state(model, rule, reads_edges_or_code, &self.contract_holds)
    }

    /// Layout-level observation holds for built-in rules (`fixed_runtime_load`, `windows_accepted`),
    /// honoring AD-2406 precedence when a profile has a complete compiler `written_doors` inventory.
    pub(crate) fn builtin_layout_holds(&self, model: &Model) -> Vec<Reason> {
        collect_builtin_layout_holds(model, &self.contract_holds)
    }
}

fn doors_layout_clean(graph: &Graph) -> bool {
    let Some(doors) = graph.written_doors() else {
        return false;
    };
    doors.complete()
        && doors.unavailable().is_none()
        && !doors.unresolved().any(|(cause, _)| {
            matches!(
                cause,
                archkeel_facts::door::UnresolvedCause::OutsideConfiguration
                    | archkeel_facts::door::UnresolvedCause::OutsideModuleTree
            )
        })
}

fn collect_builtin_layout_holds(model: &Model, contract_holds: &[Reason]) -> Vec<Reason> {
    let contract = model.contract();
    let mut holds = Vec::new();
    let mut unread = Vec::new();
    for evidence in model.graph().evidence_all() {
        let (ev_holds, ev_unread) = profile_state(contract, evidence);
        let doors_clean = doors_layout_clean(evidence);
        for reason in ev_holds {
            let unknown_imports = matches!(
                reason,
                Reason::Incomplete(archkeel_model::Incomplete::UnknownImports(_))
            );
            let syntax_coverage_gaps = matches!(
                reason,
                Reason::Incomplete(archkeel_model::Incomplete::CoverageGaps { .. })
            );
            if !unknown_imports && !(doors_clean && syntax_coverage_gaps) {
                push_unique(&mut holds, reason);
            }
        }
        for part in ev_unread {
            push_unique(&mut unread, part);
        }
    }
    for reason in contract_holds {
        push_unique(&mut holds, reason.clone());
    }
    for part in unread {
        push_unique(&mut holds, Reason::from(part));
    }
    holds
}

fn push_unique<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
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
        let (ev_holds, ev_unread) = profile_state(contract, evidence);
        // AD-2406 / AD-2260 rule 5: when compiler `written_doors` are authoritative for this rule,
        // syntax-level `CoverageGaps` from the legacy `syn` scan do not override `Source::WrittenDoors`,
        // while non-gap state holds (`NoSourceFiles`, `WorkTree`, `Runtime`, `Producer`, `split_owner`)
        // still apply.
        let written_doors_authoritative = limits::written_doors_supersede_syntax(rule, evidence);
        for reason in ev_holds {
            let unknown_imports = matches!(
                reason,
                Reason::Incomplete(archkeel_model::Incomplete::UnknownImports(_))
            );
            let syntax_coverage_gaps = matches!(
                reason,
                Reason::Incomplete(archkeel_model::Incomplete::CoverageGaps { .. })
            );
            if (reads_edges_or_code || !unknown_imports)
                && !(written_doors_authoritative && syntax_coverage_gaps)
            {
                push_unique(&mut holds, reason);
            }
        }
        for part in ev_unread {
            push_unique(&mut unread, part);
        }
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
    let mut contract_holds = Vec::new();
    // AD-450 review: the reference engine refuses a contract that names a module outside the
    // namespace, so no rule of such a run passes here.
    contract_holds.extend(
        outside_namespace(contract, graph.settings())
            .into_iter()
            .map(|reference| Cause::OutsideNamespace(reference).into()),
    );
    let all = names(model);
    contract_holds.extend(rule_failures(contract, &all));
    holds.extend(contract_holds.iter().cloned());
    Scope {
        holds,
        unread,
        contract_holds,
    }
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
    let subjects = graph
        .module_rows()
        .map(|(_, module)| module.name())
        .chain(planned())
        .collect();
    Names {
        subjects,
        targets,
        builtins: graph.builtins(),
        symbols: graph
            .construct_symbols()
            .iter()
            .filter_map(|(module, name)| {
                (graph.module_rows().any(|(_, row)| row.name() == module) && in_scope(name, module))
                    .then_some(name.as_str())
            })
            .collect(),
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
pub(crate) fn hold_run(
    contract: &Contract,
    graph: &Graph,
    holds: &mut Vec<Reason>,
    unread: &mut Vec<Part>,
) {
    for limit in limits::run_limits(contract, graph) {
        hold(limit, holds, unread);
    }
}

/// A limit of every store-accepted profile is a fact (`Cause::ProfileLimit`); a limit of some
/// profiles is a named part. Report it after observed causes.
fn hold(limit: Limit, holds: &mut Vec<Reason>, unread: &mut Vec<Part>) {
    match limit {
        Limit::Certain(subject) => holds.push(Cause::ProfileLimit(subject).into()),
        Limit::Unread(subject) => unread.push(Part::ProfileLimit(subject)),
    }
}

/// Each module reference of a component outside the namespace: a package, an exact module,
/// a public, planned or `through` entry (the module part before a colon).
pub(crate) fn outside_namespace(
    contract: &Contract,
    settings: &archkeel_model::Settings,
) -> Vec<String> {
    contract
        .components()
        .iter()
        .flat_map(|component| {
            let through = component
                .requires()
                .iter()
                .flatten()
                .flat_map(|required| required.effective_selectors());
            component
                .exact_modules()
                .iter()
                .map(|entry| entry.as_text())
                .chain(component.public().iter().flatten().map(|e| e.as_text()))
                .chain(component.planned().iter().flatten().map(|e| e.as_text()))
                .chain(through)
                .collect::<Vec<&str>>()
        })
        .map(|entry| entry.split(':').next().unwrap_or(entry))
        .filter(|module| !settings.in_namespace(module))
        .map(str::to_owned)
        .collect()
}

/// The rule failures of one contract, `rule_subject_failures` (with the layer metadata of
/// each `layer_order` rule). The profile limits of
/// `root_limits` and `inside_limits` hold only what reads them (AD-644, `limits::rule_limit`).
fn rule_failures(contract: &Contract, names: &Names<'_>) -> Vec<Reason> {
    let mut holds = Vec::new();
    for rule in contract.rules() {
        let id = archkeel_contract::head_of(rule).id().as_text();
        if let Rule::LayerOrder(order) = rule {
            if !limits::layer_gaps(contract, order).is_empty() {
                holds.push(Cause::LayerMetadata(id.to_owned()).into());
            }
        }
        if subjects::check(rule, names) == Subjects::Missing {
            holds.push(Cause::NoRuleSubjects(id.to_owned()).into());
        }
    }
    holds
}

#[cfg(test)]
#[test]
fn work_tree_and_producer_holds_survive_together() {
    let contract = crate::tests::contract(|_| {}).unwrap();
    let reply = crate::tests::reply(|reply| {
        reply["facts"]["source"]["git_head"] = serde_json::json!("unknown");
    })
    .unwrap();
    let settings = crate::gap_scope_tests::rooted().with_producer(Producer::External);
    let model = Model::derive(&contract, &reply, settings).unwrap();
    let scope = Scope::of(&model, None);
    assert!(
        scope.holds.contains(&Cause::WorkTree.into()),
        "{:?}",
        scope.holds
    );
    assert!(
        scope.holds.contains(&Cause::Producer.into()),
        "{:?}",
        scope.holds
    );
}
