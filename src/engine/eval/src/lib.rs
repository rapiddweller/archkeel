// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-eval: the rule families over the model (AD-359, AD-363, AD-370; epic #880).
//!
//! Only binding outcomes enter the run proof. A PASS requires the model's scope proof (AD-363).
//!
//! A violation can prove FAIL even in an incomplete scope. Missing proof gives UNKNOWN.
//!
//! Each model uses its own contract and source domain (AD-385).
//! Eval checks external scope, dependency direction and cycles (AD-372, AD-380, AD-384).
//!
//! # The barrier of the evaluator (AD-381)
//!
//! The twin that compiles:
//!
//! ```
//! fn rows<'m>(model: &'m archkeel_model::Model) -> archkeel_eval::RunRows<'m> {
//!     archkeel_eval::evaluate_verification(archkeel_eval::VerificationRequest::for_model(model))
//! }
//! ```
//!
//! E1. The rules of another contract next to a model: `evaluate_verification` reads only the
//!     contract of the model, so a sibling rule of the caller cannot change a verdict (E0061).
//!
//! ```compile_fail,E0061
//! use archkeel_contract::Contract;
//! use archkeel_model::Model;
//! fn forge<'m>(other: &Contract, model: &'m Model) -> archkeel_eval::RunRows<'m> {
//!     archkeel_eval::evaluate_verification(other, archkeel_eval::VerificationRequest::for_model(model))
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

mod annotation_core;
mod assignment;
mod builtin;
mod cited;
#[cfg(feature = "test-support")]
pub mod cited_testing;
#[cfg(test)]
#[path = "../tests/unit/conformity.rs"]
mod conformity;
mod construct_match;
mod constructs;
mod crossing;
mod cycles;
mod decide;
mod dependency_match;
mod direction;
mod dropped_gaps;
mod engineering;
mod external;
mod gap_effects;
mod hygiene;
mod hygiene_pairs;
mod hygiene_refs;
mod interface;
mod interface_lifecycle;
mod interface_written;
mod layout;
mod lifecycle_conformity;
mod limit_check;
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
mod requires_cause;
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
#[cfg(feature = "test-rule-count")]
pub mod testing;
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
#[path = "../tests/unit/construct_replay_tests.rs"]
mod construct_replay_tests;
#[cfg(test)]
#[path = "../tests/unit/construct_selection_tests.rs"]
mod construct_selection_tests;
#[cfg(test)]
#[path = "../tests/unit/construct_tests.rs"]
mod construct_tests;

#[cfg(test)]
#[path = "../tests/unit/layout_citation_tests.rs"]
mod layout_citation_tests;

use std::collections::BTreeMap;

use archkeel_contract::{head_of, Rule};
use archkeel_model::{Model, Reason};

pub use builtin::{Inventory, RuntimeLoad};
pub use cited::Cited;
pub use decide::{AccessDecision, AccessVerdict, Conformity, Outcome, RuleResult};
pub use engineering::EngineeringObservation;
pub use gap_effects::WindowKind;
pub use hygiene::{contract_hygiene, HygieneRows, Owners};
pub use limit_check::FileReading;
pub use premises::{decide_reach, static_serving, RulePremise, WindowDecision, WindowReviews};
pub use requires_cause::RequiresCause;
pub use run::{
    decide_run, Evaluated, RunDecisionRequest, RunOutcome, RunRows, RunScope, VerificationRequest,
};
pub use run_proof::{RunGap, RunPass};
pub use sides::{shape, Direction, Shape};
pub use signature_annotation::MismatchedSignature;
pub use uml::{UmlOutcome, UmlResult};
pub use uml_assessment::UmlDiff;
#[cfg(test)]
pub(crate) use verdict::{Decision, Verdict};
pub use violation::{
    ConstructViolation, CycleStep, Cyclic, EvidenceOrigin, Layered, Published, UnusedItem,
    Violation,
};
pub use window_approval::{
    ApprovalRejection, ClassDelta, ClassDraft, RejectedApproval, WindowApprovals,
};
pub use window_effects::rule_window_kinds;

/// The outcome of each rule of the contract of the model, in contract order. The rules and the
/// sibling rules come only from the model: a caller cannot pass another contract, so a
/// rule of another contract cannot change a verdict (AD-381). A tree hold replaces a passing row
/// with a named gap.
#[cfg(test)]
pub(crate) fn evaluate(model: &Model, hold: Option<&Reason>) -> Vec<Outcome> {
    evaluate_scanned(
        model,
        hold,
        None,
        &WindowApprovals::decide(model, None, false),
        &proof::Scope::of(model),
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
    selection::binding_rules(model)
        .map(|rule| outcome(rule, model, tree_hold, test_scope, approvals, scope).0)
        .collect()
}

/// Evaluate the checks requested for verification and retain their findings and holds.
pub fn evaluate_verification<'m>(request: VerificationRequest<'m, '_>) -> RunRows<'m> {
    let VerificationRequest {
        model,
        tree_hold,
        test_scope,
        uml,
        fixed,
        window_reviews,
    } = request;
    let mut approvals = BTreeMap::new();
    let mut coverage = BTreeMap::new();
    let mut derived = model.map(|model| (model, proof::Scope::of(model)));
    let mut inventory_holds = Vec::new();
    if let Ok((model, scope)) = &mut derived {
        inventory_holds = builtin::inventory_holds(model, scope, test_scope);
        if fixed.is_some() && inventory_holds.is_empty() {
            scope.outside_effects = gap_effects::outside_effects(model, uml.is_some());
        }
        approvals.insert(
            model.serial(),
            WindowApprovals::decide(model, window_reviews, inventory_holds.is_empty()),
        );
    }
    let no_approvals = WindowApprovals::default();
    let root = model
        .ok()
        .and_then(|model| approvals.get(&model.serial()))
        .unwrap_or(&no_approvals);
    let scoped = derived.as_ref().map_err(|(reason, _)| *reason);
    let builtins = fixed.map(|rule| {
        (
            builtin::windows_accepted(scoped, rule, test_scope, root, inventory_holds),
            builtin::fixed_runtime_load(scoped, rule, test_scope, root),
        )
    });
    if let (Ok((model, scope)), Some((inventory, _))) = (&mut derived, &builtins) {
        scope.record_inventory(model, inventory.complete);
    }
    let engineering = match &derived {
        Ok((model, scope)) => {
            let written = model
                .contract()
                .rules()
                .iter()
                .filter(|rule| !archkeel_contract::is_binding(rule))
                .map(|rule| {
                    let (result, coverage) =
                        outcome(rule, model, tree_hold, test_scope, root, scope);
                    EngineeringObservation::written(rule, result, coverage)
                })
                .collect();
            Ok(engineering::observations(
                model, scope, tree_hold, test_scope, written,
            ))
        }
        Err((why, Some((root, _)))) if archkeel_contract::requests_observations(root) => {
            Err((*why).clone())
        }
        Err(_) => Ok(Vec::new()),
    };
    let scoped = derived.as_ref().map_err(|(reason, _)| *reason);
    let rules = match &derived {
        Ok((model, scope)) => {
            let rows = evaluate_scanned(model, tree_hold, test_scope, root, scope);
            coverage.insert(
                model.serial(),
                scope_order::run_causes(model, scope_order::RunCoverage::All, scope),
            );
            rows
        }
        Err((reason, Some((contract, sizes)))) => selection::binding_written(contract)
            .map(|rule| {
                let found = match rule {
                    Rule::Limit(spec) => {
                        limit_check::assess(spec, sizes.get(spec.head().id().as_text()), None)
                            .into()
                    }
                    _ => violation::Check::default(),
                };
                let evidence = decide::RuleEvidence::default();
                decide::decide(Err(reason), rule, found, tree_hold, None, root, evidence)
            })
            .collect(),
        Err((_, None)) => Vec::new(),
    };
    let uml = uml.map(|(id, target)| {
        let comparison =
            scoped.map(|(model, scope)| uml::decide_uml(model, target, test_scope, root, scope));
        (id, comparison.map_err(Clone::clone))
    });
    RunRows {
        engineering,
        rules,
        uml,
        builtins,
        approvals,
        coverage,
    }
}

fn outcome(
    rule: &Rule,
    model: &Model,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
    scope: &proof::Scope,
) -> (Outcome, Option<limit_check::FileCoverage>) {
    let id = head_of(rule).id().as_text();
    #[cfg(feature = "test-rule-count")]
    construct_match::record_rule_execution(id);
    let test_scope = test_scope.filter(|_| gap_effects::reads_excluded_sources(model, rule));
    let public = match rule {
        Rule::UnusedPublic(rule) => published::judge(model, rule, scope),
        _ => published::PublicUse::default(),
    };
    let mut exceptions = std::collections::BTreeSet::new();
    let mut assessed_holds = None;
    let mut written_holds = None;
    let mut unused_allowances = Vec::new();
    let mut access_decisions = Vec::new();
    let mut coverage = None;
    let found = match rule {
        Rule::Limit(rule) => {
            let mut assessment = limit_check::assess(rule, model.file_size(id), Some(model));
            coverage = assessment.coverage.take();
            let check = violation::Check::from(assessment);
            assessed_holds = Some(check.holds);
            check.violations.into()
        }
        Rule::SignatureConformity(_) => signature_conformity::check(rule, model),
        Rule::CompleteAssignment(rule) => {
            let source = rule.source().as_text();
            assignment::check(id, source, model).into()
        }
        Rule::RootLayout(rule) => layout::check(id, rule, model),
        Rule::InterfaceBoundary(spec) => {
            let (check, written) = interface::check(id, spec, rule, model, scope);
            written_holds = Some(written);
            check
        }
        Rule::ExternalDependencyScope(rule) => {
            let (violations, unused) = external::dependency_scope(id, rule, model);
            unused_allowances = unused;
            violations.into()
        }
        Rule::CompleteExternalScope(rule) => external::complete_scope(id, rule, model).into(),
        Rule::ForbiddenDependency(rule) => {
            let (violations, holds, unused) = direction::forbidden(id, rule, model);
            assessed_holds = Some(holds);
            unused_allowances = unused;
            violations.into()
        }
        Rule::SiblingIsolation(rule) => direction::siblings(id, rule, model).into(),
        Rule::CompleteRequires(spec) => {
            let out = direction::requires(id, spec, rule, model, scope);
            assessed_holds = Some(out.holds);
            written_holds = Some(out.written_holds);
            access_decisions = out.access_decisions;
            out.violations.into()
        }
        Rule::LayerOrder(rule) => direction::layers(id, rule, model),
        Rule::NoComponentCycles(rule) => {
            cycles::check(id, rule, model, &scope.component_cycles).into()
        }
        Rule::ForbiddenConstruct(rule) => {
            let assessment = construct_match::assess(model, rule);
            exceptions = assessment.exceptions;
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
        exceptions,
        holds: scope_order::read_rule(
            model,
            rule,
            public.unused.is_empty(),
            scope,
            scope_order::AssessedHolds {
                assessed: assessed_holds,
                written: written_holds,
            },
        ),
        windows: window_effects::rule_windows(model, rule),
        premises: premises::for_rule(model, rule, public.stated_users),
    };
    let mut outcome = decide::decide(
        Ok(model),
        rule,
        found,
        tree_hold,
        test_scope,
        approvals,
        evidence,
    );
    outcome.unused_allowances = unused_allowances;
    outcome.access_decisions = access_decisions;
    (outcome, coverage)
}

#[cfg(test)]
#[path = "../tests/unit/eval_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/external_tests.rs"]
mod external_tests;

#[cfg(test)]
#[path = "../tests/unit/graph_tests.rs"]
mod graph_tests;

#[cfg(test)]
#[path = "../tests/unit/scope_tests.rs"]
mod scope_tests;

#[cfg(test)]
#[path = "../tests/unit/profile_limit_tests.rs"]
mod profile_limit_tests;

#[cfg(test)]
#[path = "../tests/unit/receipt_tests.rs"]
mod receipt_tests;

#[cfg(test)]
#[path = "../tests/unit/direction_tests.rs"]
mod direction_tests;

#[cfg(test)]
#[path = "../tests/unit/direction_scope_tests.rs"]
mod direction_scope_tests;

#[cfg(test)]
#[path = "../tests/unit/gap_scope_tests.rs"]
mod gap_scope_tests;

#[cfg(test)]
#[path = "../tests/unit/gap_effect_tests.rs"]
mod gap_effect_tests;
#[cfg(test)]
#[path = "../tests/unit/trojan_horse_reach_tests.rs"]
mod trojan_horse_reach_tests;

#[cfg(test)]
#[path = "../tests/unit/cycle_receipt_tests.rs"]
mod cycle_receipt_tests;

#[cfg(test)]
#[path = "../tests/unit/drop_rule_tests.rs"]
mod drop_rule_tests;

#[cfg(test)]
#[path = "../tests/unit/coverage_tests.rs"]
mod coverage_tests;

#[cfg(test)]
#[path = "../tests/unit/coverage_matrix_tests.rs"]
mod coverage_matrix_tests;

#[cfg(test)]
#[path = "../tests/unit/directory_tree_tests.rs"]
mod directory_tree_tests;
#[cfg(test)]
#[path = "../tests/unit/namespace_tests.rs"]
mod namespace_tests;

#[cfg(test)]
#[path = "../tests/unit/join_tests.rs"]
mod join_tests;

#[cfg(test)]
#[path = "../tests/unit/joined_authority_tests.rs"]
mod joined_authority_tests;
#[cfg(test)]
#[path = "../tests/unit/rule_kind_tests.rs"]
mod rule_kind_tests;
#[cfg(test)]
#[path = "../tests/unit/tree_tests.rs"]
mod tree_tests;

#[cfg(test)]
#[path = "../tests/unit/dropped_gap_tests.rs"]
mod dropped_gap_tests;

#[cfg(test)]
#[path = "../tests/unit/scoped_requires_tests.rs"]
mod scoped_requires_tests;

#[cfg(test)]
#[path = "../tests/unit/evidence_scope_tests.rs"]
mod evidence_scope_tests;

#[cfg(test)]
#[path = "../tests/unit/evidence_scope_controls_tests.rs"]
mod evidence_scope_controls_tests;

#[cfg(test)]
#[path = "../tests/unit/written_doors_soundness_tests.rs"]
mod written_doors_soundness_tests;

#[cfg(test)]
#[path = "../tests/unit/evidence_scope_p0_tests.rs"]
mod evidence_scope_p0_tests;
