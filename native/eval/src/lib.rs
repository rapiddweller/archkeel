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

#![deny(unreachable_pub)]

mod assignment;
mod builtin;
#[cfg(test)]
mod conformity;
mod constructs;
mod cycles;
mod decide;
mod direction;
mod external;
mod file_size;
mod interface;
mod layout;
mod run;
mod run_proof;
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

#[cfg(test)]
mod construct_tests;

#[cfg(test)]
mod layout_citation_tests;

use archkeel_contract::{head_of, FileSize, Rule};
use archkeel_facts::identity::{stable_id, Part as IdentityPart};
use archkeel_model::{Model, ModelTree, Reason};

pub use builtin::{fixed_runtime_load, windows_accepted, Inventory, RuntimeLoad};
pub use decide::{Conformity, Outcome, RulePremise, RuleResult};
pub use file_size::OversizedFile;
pub use run::{decide_run, decide_system, Evaluated, RunOutcome, RunRows, RunScope, SystemOutcome};
pub use run_proof::{RunGap, RunPass};
pub use uml::{decide_uml, UmlOutcome, UmlResult};
pub use uml_assessment::UmlDiff;
pub use verdict::{Decision, Verdict};
pub use violation::{Cited, ConstructViolation, CycleStep, Cyclic, Layered, Published, Violation};

/// The outcome of each rule of the contract of the model, in contract order. The rules and the
/// sibling rules come only from `model.contract()`: a caller cannot pass another contract, so a
/// rule of another contract cannot change a verdict (AD-381). A tree hold replaces a passing row
/// with a named gap.
pub fn evaluate(model: &Model, hold: Option<&Reason>) -> Vec<Outcome> {
    evaluate_scanned(model, hold, None)
}

/// Evaluate after a scan. An implicit exclusion can leave source facts missing, but file
/// sizes are measured independently of language collection.
pub fn evaluate_scanned(
    model: &Model,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
) -> Vec<Outcome> {
    let rules = model.contract().rules();
    rules
        .iter()
        .map(|rule| outcome(rule, rules, model, tree_hold, test_scope))
        .collect()
}

/// The outcome of each rule of each contract of a tree: the root rules first, then the rules of
/// each mount in the order of the walk. Each rule reads the model of its own contract (AD-385).
pub fn evaluate_tree(tree: &ModelTree) -> Vec<Outcome> {
    tree.models()
        .flat_map(|model| evaluate(model, None))
        .collect()
}

#[cfg(feature = "test-rule-count")]
thread_local! {
    static RULE_EXECUTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count the declared rules executed on the current thread.
#[cfg(feature = "test-rule-count")]
pub fn rule_execution_count() -> usize {
    RULE_EXECUTIONS.get()
}

fn outcome(
    rule: &Rule,
    rules: &[Rule],
    model: &Model,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
) -> Outcome {
    #[cfg(feature = "test-rule-count")]
    RULE_EXECUTIONS.set(RULE_EXECUTIONS.get() + 1);
    let id = head_of(rule).id().as_text();
    let test_scope = test_scope.filter(|_| !matches!(rule, Rule::FileSize(_)));
    let found = match rule {
        Rule::FileSize(rule) => Ok(file_size_violations(id, rule, model)),
        Rule::CompleteAssignment(rule) => {
            let source = rule.source().as_text();
            Ok(assignment::check(
                id,
                source,
                model.unassigned_modules(source),
            ))
        }
        Rule::RootLayout(rule) => layout::check(id, rule, model),
        Rule::InterfaceBoundary(rule) => Ok(interface::check(id, rule, model)),
        Rule::ExternalDependencyScope(rule) => Ok(external::dependency_scope(id, rule, model)),
        Rule::CompleteExternalScope(rule) => Ok(external::complete_scope(id, rule, rules, model)),
        Rule::ForbiddenDependency(rule) => Ok(direction::forbidden(id, rule, model)),
        Rule::SiblingIsolation(rule) => Ok(direction::siblings(id, rule, model)),
        Rule::CompleteRequires(rule) => Ok(direction::requires(id, rule, model)),
        Rule::LayerOrder(rule) => direction::layers(id, rule, model),
        Rule::NoComponentCycles(rule) => Ok(cycles::check(id, rule, model)),
        Rule::ForbiddenConstruct(rule) => constructs::check(id, rule, model),
        // A missing user invalidates the proof that a public item has no user.
        Rule::UnusedPublic(rule) => match test_scope {
            Some(reason) => Err(reason.clone()),
            None => Ok(unused_public::check(id, rule, model)),
        },
    };
    decide::decide(model, rule, found, tree_hold, test_scope)
}

fn file_size_violations(id: &str, rule: &FileSize, model: &Model) -> Vec<Violation> {
    let Some(sizes) = model.file_size(rule) else {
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
#[path = "tree_tests.rs"]
mod tree_tests;

#[cfg(test)]
#[path = "tree_scope_tests.rs"]
mod tree_scope_tests;

#[cfg(test)]
#[path = "tree_edge_tests.rs"]
mod tree_edge_tests;

#[cfg(test)]
#[path = "dropped_gap_tests.rs"]
mod dropped_gap_tests;

#[cfg(test)]
#[path = "scoped_requires_tests.rs"]
mod scoped_requires_tests;
