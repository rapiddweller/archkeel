// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-eval: the rule families over the model (AD-359, AD-363, AD-370; epic #880).
//!
//! Each rule gives one `Outcome`. An outcome holds a `Decision`, never a bare `Verdict`: a PASS
//! comes only from the scope proof of the model (AD-363).
//!
//! Slice S1 decides `complete_assignment` and `root_layout`: they read only the modules, the
//! packages and the owners of the model. A violation is a fact also in an incomplete scope, so
//! FAIL needs no proof. Each other verdict comes from the scope proof of the model (slice S4,
//! AD-378): PASS with the proof, else UNKNOWN with its reason.
//!
//! Slice S2 decides `external_dependency_scope` and `complete_external_scope`: they read only the
//! resolved imports with their typed targets, the modules and the owners (AD-372).
//!
//! An inside-contract tree (AD-385): each contract of the tree has its own model with the source
//! domain of its mount, and each rule reads the model of its own contract (`evaluate_tree`).
//!
//! Slice S5 decides the direction kinds (AD-380): `forbidden_dependency`, `sibling_isolation`,
//! `complete_requires` and `layer_order`.
//!
//! Slice S7 decides `no_component_cycles` at component and module level (AD-384).
//!
//! # The barrier of the evaluator (AD-381)
//!
//! The twin that compiles:
//!
//! ```
//! fn outcomes(model: &archkeel_model::Model) -> Vec<archkeel_eval::Outcome> {
//!     archkeel_eval::evaluate(model, None)
//! }
//! ```
//!
//! E1. The rules of another contract next to a model: `evaluate` reads only the contract of
//!     the model, so a sibling rule of the caller cannot change a verdict (E0061).
//!
//! ```compile_fail,E0061
//! use archkeel_contract::Contract;
//! use archkeel_model::Model;
//! fn forge(other: &Contract, model: &Model) -> Vec<archkeel_eval::Outcome> {
//!     archkeel_eval::evaluate(other, model, None)
//! }
//! ```
//!
//! A caller cannot replace eval's run verdict (E0616).
//!
//! ```compile_fail,E0616
//! use archkeel_eval::{Conformity, RunOutcome};
//! fn forge(mut previous: RunOutcome) -> RunOutcome {
//!     previous.status = Conformity::Pass;
//!     previous
//! }
//! ```
//!
//! A caller cannot replace the evaluated rows after the run decision (E0616).
//!
//! ```compile_fail,E0616
//! use archkeel_eval::{Evaluated, RunRows};
//! fn forge<'m>(mut previous: Evaluated<'m>, rows: RunRows<'m>) -> Evaluated<'m> {
//!     previous.rows = rows;
//!     previous
//! }
//! ```

#![deny(unreachable_pub)]

mod assignment;
mod builtin;
#[cfg(test)]
mod conformity;
mod construct_match;
mod constructs;
mod crossing;
mod cycles;
mod decide;
mod dependency_match;
mod direction;
mod dropped_gaps;
mod external;
mod file_size;
mod gap_effects;
mod hygiene;
mod hygiene_pairs;
mod hygiene_refs;
mod interface;
mod interface_lifecycle;
mod interface_written;
mod layout;
mod limits;
mod needed;
mod pair_reads;
mod premises;
mod profiles;
mod proof;
mod provider_door;
mod published;
mod receipts;
mod requires;
mod requires_written;
mod run;
mod run_proof;
mod scope_order;
mod scope_receipt;
mod selection;
mod sides;
mod signature_annotation;
mod signature_conformity;
mod subjects;
mod uml;
mod uml_assessment;
mod uml_details;
mod uml_inventory;
mod uml_scope;
mod uml_scope_symbols;
mod uml_symbols;
mod unused_public;
mod verdict;
mod violation;
mod window_approval;
mod window_effects;
mod written_coverage;

#[cfg(test)]
mod construct_replay_tests;
#[cfg(test)]
mod construct_selection_tests;
#[cfg(test)]
mod construct_tests;

#[cfg(test)]
mod layout_citation_tests;

use std::collections::BTreeMap;

use std::cell::OnceCell;

use archkeel_contract::{fixed_runtime_load::FixedRuntimeLoadRule, head_of, FileSize, Rule};
use archkeel_facts::identity::{stable_id, Part as IdentityPart};
use archkeel_model::{ComponentCycle, Model, ModelTree, Reason, UmlTarget};

pub use builtin::{Inventory, RuntimeLoad};
pub use decide::{Conformity, Outcome, RulePremise, RuleResult};
pub use file_size::OversizedFile;
pub use gap_effects::WindowKind;
pub use hygiene::{contract_hygiene, Owners};
pub use premises::{decide_reach, static_serving};
pub use run::{decide_run, Evaluated, RunOutcome, RunRows, RunScope};
pub use run_proof::{RunGap, RunPass};
pub use sides::{shape, Direction, Shape};
pub use signature_conformity::MismatchedSignature;
pub use uml::{UmlOutcome, UmlResult};
pub use uml_assessment::UmlDiff;
pub use verdict::{Decision, ScopeComplete, Verdict};
pub use violation::{
    Cited, ConstructViolation, CycleStep, Cyclic, EvidenceOrigin, Layered, Published, Violation,
};
pub use window_approval::{ApprovalRejection, RejectedApproval, WindowApprovals, WindowDecision};
pub use window_effects::rule_window_kinds;

/// The outcome of each rule of the contract of the model, in contract order. The rules and the
/// sibling rules come only from `model.contract()`: a caller cannot pass another contract, so a
/// rule of another contract cannot change a verdict (AD-381). A tree hold replaces a passing row
/// with a named gap.
pub fn evaluate(model: &Model, hold: Option<&Reason>) -> Vec<Outcome> {
    evaluate_scanned(
        model,
        hold,
        None,
        &WindowApprovals::decide(model),
        &proof::Scope::of(model, None),
    )
}

/// Evaluate after a scan. An implicit exclusion holds only the rules that read the missing facts.
fn evaluate_scanned(
    model: &Model,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
    scope: &proof::Scope,
) -> Vec<Outcome> {
    let rules = model.contract().rules();
    let component_cycles = OnceCell::new();
    rules
        .iter()
        .map(|rule| {
            outcome(
                rule,
                model,
                tree_hold,
                test_scope,
                approvals,
                (scope, &component_cycles),
            )
        })
        .collect()
}

/// Evaluate the checks requested for verification and retain their findings and holds.
pub fn evaluate_verification<'m>(
    models: Result<&'m ModelTree, &Reason>,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    uml: Option<(String, &UmlTarget)>,
    fixed: Option<&FixedRuntimeLoadRule>,
) -> RunRows<'m> {
    let mut approvals = BTreeMap::new();
    let mut coverage = BTreeMap::new();
    let derived = models.map(|tree| (tree, proof::Scope::of(tree.root(), Some(tree))));
    let scoped = derived.as_ref().map_err(|reason| *reason);
    let rules = scoped
        .ok()
        .into_iter()
        .flat_map(|(tree, scope)| tree.models().map(move |model| (model, scope)))
        .map(|(model, scope)| {
            let decisions = WindowApprovals::decide(model);
            let rows = evaluate_scanned(model, tree_hold, test_scope, &decisions, scope);
            coverage.insert(
                model.serial(),
                scope_order::run_causes(model, scope_order::RunCoverage::All, scope),
            );
            approvals.insert(model.serial(), decisions);
            (model, rows)
        })
        .collect();
    let no_approvals = WindowApprovals::default();
    let root = models
        .ok()
        .and_then(|tree| approvals.get(&tree.root().serial()))
        .unwrap_or(&no_approvals);
    let uml = uml.map(|(id, target)| {
        let comparison =
            scoped.map(|(tree, scope)| uml::decide_uml(tree, target, test_scope, root, scope));
        (id, comparison.map_err(Clone::clone))
    });
    let builtins = fixed.map(|rule| {
        (
            builtin::windows_accepted(scoped, rule, test_scope, root),
            builtin::fixed_runtime_load(scoped, rule, test_scope, root),
        )
    });
    RunRows {
        rules,
        uml,
        builtins,
        approvals,
        coverage,
    }
}

/// The outcome of each rule of each contract of a tree: the root rules first, then the rules of
/// each mount in the order of the walk. Each rule reads the model of its own contract (AD-385).
pub fn evaluate_tree(tree: &ModelTree) -> Vec<Outcome> {
    let scope = proof::Scope::of(tree.root(), Some(tree));
    tree.models()
        .flat_map(|model| {
            evaluate_scanned(model, None, None, &WindowApprovals::decide(model), &scope)
        })
        .collect()
}

#[cfg(feature = "test-rule-count")]
thread_local! {
    static RULE_EXECUTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static RULE_EXECUTIONS_BY_ID: std::cell::RefCell<std::collections::BTreeMap<String, usize>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Count the declared rules executed on the current thread.
#[cfg(feature = "test-rule-count")]
pub fn rule_execution_count() -> usize {
    RULE_EXECUTIONS.get()
}

/// Count the declared executions of each rule on the current thread in test builds.
#[cfg(feature = "test-rule-count")]
pub fn rule_execution_counts() -> std::collections::BTreeMap<String, usize> {
    RULE_EXECUTIONS_BY_ID.with(|counts| counts.borrow().clone())
}

/// Count construct assessments on the current thread in test builds.
#[cfg(feature = "test-rule-count")]
pub fn construct_assessment_count() -> usize {
    construct_match::ASSESSMENTS.get()
}

fn outcome(
    rule: &Rule,
    model: &Model,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
    (scope, component_cycles): (&proof::Scope, &OnceCell<Vec<ComponentCycle>>),
) -> Outcome {
    #[cfg(feature = "test-rule-count")]
    RULE_EXECUTIONS.set(RULE_EXECUTIONS.get() + 1);
    let id = head_of(rule).id().as_text();
    #[cfg(feature = "test-rule-count")]
    RULE_EXECUTIONS_BY_ID.with(|counts| {
        *counts.borrow_mut().entry(id.to_owned()).or_default() += 1;
    });
    let test_scope = test_scope.filter(|_| gap_effects::reads_excluded_sources(model, rule));
    let public = match rule {
        Rule::UnusedPublic(rule) => published::judge(model, rule),
        _ => published::PublicUse::default(),
    };
    let mut assessed_holds = None;
    let mut unused_allowances = Vec::new();
    let found = match rule {
        Rule::FileSize(rule) => file_size_violations(id, rule, model).into(),
        Rule::SignatureConformity(_) => signature_conformity::check(id, model),
        Rule::CompleteAssignment(rule) => {
            let source = rule.source().as_text();
            assignment::check(id, source, model).into()
        }
        Rule::RootLayout(rule) => layout::check(id, rule, model),
        Rule::InterfaceBoundary(rule) => interface::check(id, rule, model).into(),
        Rule::ExternalDependencyScope(rule) => {
            let (violations, unused) = external::dependency_scope(id, rule, model);
            unused_allowances = unused;
            violations.into()
        }
        Rule::CompleteExternalScope(rule) => {
            external::complete_scope(id, rule, model.contract().rules(), model).into()
        }
        Rule::ForbiddenDependency(rule) => {
            let (violations, holds, unused) = direction::forbidden(id, rule, model);
            assessed_holds = Some(holds);
            unused_allowances = unused;
            violations.into()
        }
        Rule::SiblingIsolation(rule) => direction::siblings(id, rule, model).into(),
        Rule::CompleteRequires(rule) => {
            let (violations, holds) = direction::requires(id, rule, model);
            assessed_holds = Some(holds);
            violations.into()
        }
        Rule::LayerOrder(rule) => direction::layers(id, rule, model),
        Rule::NoComponentCycles(rule) => cycles::check(id, rule, model, component_cycles).into(),
        Rule::ForbiddenConstruct(rule) => {
            let assessment = construct_match::assess(model, rule);
            assessed_holds = Some(assessment.holds);
            unused_allowances = assessment.unused;
            constructs::check(id, rule, assessment.matched, assessment.matching_hold)
        }
        // A missing user invalidates the proof that a public item has no user.
        Rule::UnusedPublic(_) => match test_scope {
            Some(_) => violation::Check::default(),
            None => unused_public::check(id, &public.unused),
        },
    };
    let evidence = decide::RuleEvidence {
        holds: scope_order::read_rule(model, rule, public.unused.is_empty(), scope, assessed_holds),
        windows: window_effects::rule_windows(model, rule),
        premises: premises::for_rule(model, rule, public.stated_users),
    };
    let mut outcome = decide::decide(
        model, rule, found, tree_hold, test_scope, approvals, evidence,
    );
    outcome.unused_allowances = unused_allowances;
    outcome
}

fn file_size_violations(id: &str, rule: &FileSize, model: &Model) -> Vec<Violation> {
    let Some(sizes) = model.file_size(id) else {
        return Vec::new();
    };
    let mut found: Vec<_> = sizes
        .lines
        .iter()
        .filter(|(_, lines)| *lines > rule.max_lines())
        .map(|(path, &lines)| {
            Violation::FileSize(Box::new(OversizedFile {
                id: stable_id("VIO", &[IdentityPart::Text(id), IdentityPart::Text(path)]),
                rule: id.to_owned(),
                path: path.clone(),
                lines,
            }))
        })
        .collect();
    found.sort_by(|a, b| a.id().cmp(b.id()));
    found
}

#[cfg(test)]
#[path = "eval_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "external_tests.rs"]
mod external_tests;

#[cfg(test)]
#[path = "graph_tests.rs"]
mod graph_tests;

#[cfg(test)]
#[path = "scope_tests.rs"]
mod scope_tests;

#[cfg(test)]
#[path = "profile_limit_tests.rs"]
mod profile_limit_tests;

#[cfg(test)]
#[path = "receipt_tests.rs"]
mod receipt_tests;

#[cfg(test)]
#[path = "direction_tests.rs"]
mod direction_tests;

#[cfg(test)]
#[path = "direction_scope_tests.rs"]
mod direction_scope_tests;

#[cfg(test)]
#[path = "gap_scope_tests.rs"]
mod gap_scope_tests;

#[cfg(test)]
#[path = "gap_effect_tests.rs"]
mod gap_effect_tests;
#[cfg(test)]
#[path = "trojan_horse_reach_tests.rs"]
mod trojan_horse_reach_tests;

#[cfg(test)]
#[path = "cycle_receipt_tests.rs"]
mod cycle_receipt_tests;

#[cfg(test)]
#[path = "drop_rule_tests.rs"]
mod drop_rule_tests;

#[cfg(test)]
#[path = "coverage_tests.rs"]
mod coverage_tests;

#[cfg(test)]
#[path = "coverage_matrix_tests.rs"]
mod coverage_matrix_tests;

#[cfg(test)]
#[path = "directory_tree_tests.rs"]
mod directory_tree_tests;
#[cfg(test)]
#[path = "namespace_tests.rs"]
mod namespace_tests;

#[cfg(test)]
#[path = "join_tests.rs"]
mod join_tests;

#[cfg(test)]
#[path = "joined_authority_tests.rs"]
mod joined_authority_tests;
#[cfg(test)]
#[path = "rule_kind_tests.rs"]
mod rule_kind_tests;
#[cfg(test)]
#[path = "tree_tests.rs"]
mod tree_tests;

#[cfg(test)]
#[path = "dropped_gap_tests.rs"]
mod dropped_gap_tests;

#[cfg(test)]
#[path = "scoped_requires_tests.rs"]
mod scoped_requires_tests;
