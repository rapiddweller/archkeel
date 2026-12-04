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
    claims, in_scope, Cause, Graph, Held, Model, ModelTree, Part, Producer, Reason,
    RuntimeObservation,
};

pub(crate) struct Scope {
    pub(crate) holds: Vec<Reason>,
    pub(crate) unread: Vec<Part>,
}

impl Scope {
    pub(crate) fn of(model: &Model, tree: Option<&ModelTree>) -> Self {
        let observed = tree.map_or_else(|| model.graph(), ModelTree::observed_graph);
        state_with(model, tree, observed)
    }

    pub(crate) fn rule_holds(&self, layout: bool) -> impl Iterator<Item = &Reason> {
        self.holds.iter().filter(move |reason| match reason {
            Reason::NotComplete(Cause::PairGaps(_)) => false,
            Reason::Incomplete(archkeel_model::Incomplete::UnknownImports(_)) => !layout,
            _ => true,
        })
    }
}

fn state_with(model: &Model, tree: Option<&ModelTree>, graph: &Graph) -> Scope {
    let contract = model.contract();
    let mut holds = Vec::new();
    let mut unread = Vec::new();
    let mounting = contract
        .components()
        .iter()
        .any(|item| item.inside().is_some());
    if mounting && tree.is_none() {
        unread.push(Part::MountedTree);
    }
    holds.extend(graph.incomplete().iter().copied().map(Reason::Incomplete));
    // Keep the aggregate for run coverage (AD-385). Rules read pairs through their own scopes.
    if tree.is_some_and(|tree| !tree.mounts().is_empty()) {
        let gaps = graph
            .observed()
            .observed_pairs()
            .filter(|(_, _, id)| !graph.windows().contains_key(*id));
        if let Some(held) = Held::with_ids(gaps) {
            holds.push(Cause::PairGaps(held).into());
        }
    }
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
    // AD-450 review: the reference engine refuses a contract that names a module outside the
    // namespace, so no rule of such a run passes here.
    holds.extend(
        outside_namespace(contract, graph.settings().namespace())
            .into_iter()
            .map(|reference| Cause::OutsideNamespace(reference).into()),
    );
    let all = names(model);
    holds.extend(rule_failures(contract, &all));
    holds.extend(split_owner(contract.components(), graph));
    // `_inside_rule_results`: the clip and the subject check of each mount are coverage failures
    // of the whole run; the limits of a mount hold what reads them (AD-644).
    for mount in tree.into_iter().flat_map(ModelTree::mounts) {
        if let Some(parent) = mount.clipped_parent() {
            holds.push(Cause::InsideSourceDomain(parent.to_owned()).into());
        }
        holds.extend(split_owner(mount.contract().components(), graph));
        let scoped = names(mount);
        holds.extend(rule_failures(mount.contract(), &scoped));
    }
    if let Some(parent) = tree.and_then(ModelTree::missing_parent) {
        unread.push(Part::MountParent(parent.to_owned()));
    }
    Scope { holds, unread }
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
        .filter(|(id, _)| model.holds(*id))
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
                (graph
                    .module_rows()
                    .any(|(id, row)| model.holds(id) && row.name() == module)
                    && in_scope(name, module))
                .then_some(name.as_str())
            })
            .collect(),
    }
}

/// The holds of one rule by its profile limits (AD-644, `limits::rule_limit`), then by a feature
/// that the collector states as unsupported and that the rule reads (AD-500). `Scope::complete`
/// reads it after the state of the scope.
pub(crate) fn hold_rule(
    contract: &Contract,
    graph: &Graph,
    rule: &Rule,
    holds: &mut Vec<Reason>,
    unread: &mut Vec<Part>,
) {
    for limit in limits::rule_limit(contract, rule, graph) {
        hold(limit, holds, unread);
    }
    holds.extend(
        limits::stated_holds(contract, rule, graph)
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
    for limit in limits::run_limits(contract, graph, graph.settings().compared_budgets()) {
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
fn outside_namespace(contract: &Contract, namespace: &str) -> Vec<String> {
    if namespace.is_empty() {
        return Vec::new();
    }
    contract
        .components()
        .iter()
        .flat_map(|component| {
            let through = component
                .requires()
                .iter()
                .flatten()
                .flat_map(|required| required.through());
            component
                .packages()
                .iter()
                .chain(component.exact_modules())
                .map(|entry| entry.as_text())
                .chain(component.public().iter().flatten().map(|e| e.as_text()))
                .chain(component.planned().iter().flatten().map(|e| e.as_text()))
                .chain(through.map(|e| e.as_text()))
                .collect::<Vec<&str>>()
        })
        .map(|entry| entry.split(':').next().unwrap_or(entry))
        .filter(|module| !in_scope(module, namespace))
        .map(str::to_owned)
        .collect()
}

/// The rule failures of one contract, `rule_subject_failures` (with the layer metadata of
/// each `layer_order` rule). The profile limits of
/// `root_limits` and `inside_limits` hold only what reads them (AD-644, `limits::rule_limit`).
fn rule_failures(contract: &Contract, names: &Names<'_>) -> Vec<Reason> {
    let components = contract.components();
    let mut holds = Vec::new();
    for rule in contract.rules() {
        let id = archkeel_contract::head_of(rule).id().as_text();
        if let Rule::LayerOrder(order) = rule {
            if !limits::layer_gaps(contract, order).is_empty() {
                holds.push(Cause::LayerMetadata(id.to_owned()).into());
            }
        }
        if subjects::check(rule, components, names) == Subjects::Missing {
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
