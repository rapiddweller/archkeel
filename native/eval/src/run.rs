// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide runs and systems from the results of their rules and parts.

use std::collections::BTreeMap;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_model::{Cause, Model, ModelTree, Reason, UmlTarget};

use crate::builtin::{Inventory, RuntimeLoad};
use crate::decide::{Conformity, Outcome, RuleResult};
use crate::run_proof::{pass_run, RunGap, RunPass};
use crate::uml::UmlResult;
use crate::window_approval::WindowApprovals;

/// Whether the model covers the run, with the first reason when it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunScope {
    /// There is evidence for the whole scope.
    Complete,
    /// A reason holds the scope open.
    Open(Reason),
}

impl schemars::JsonSchema for RunScope {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "RunScope".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl serde::Serialize for RunScope {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            RunScope::Complete => serializer.serialize_str("complete"),
            RunScope::Open(reason) => serializer.collect_str(reason),
        }
    }
}

/// Decide run scope and give its hold reasons and whether they account for every gap.
fn run_scope(
    models: Result<&ModelTree, &Reason>,
    test_scope: Option<&Reason>,
    rows: &RunRows<'_>,
) -> (RunScope, Vec<Reason>, bool) {
    let models = match models {
        Ok(models) => models,
        Err(reason) => {
            let mut holds = vec![reason.clone()];
            holds.extend(test_scope.filter(|test| *test != reason).cloned());
            return (RunScope::Open(reason.clone()), holds, false);
        }
    };
    let mut holds: Vec<_> = test_scope.into_iter().cloned().collect();
    let mut accounted = true;
    for model in models.models() {
        let Some((reasons, all)) = rows.coverage.get(&model.serial()) else {
            holds.push(Cause::Receipt("the verification did not evaluate this scope").into());
            accounted = false;
            continue;
        };
        let applicable = rows.approvals.get(&model.serial());
        holds.extend(
            reasons
                .iter()
                .filter(|reason| {
                    let Reason::NotComplete(Cause::ScopedGaps(scoped)) = reason else {
                        return true;
                    };
                    applicable.is_none_or(|approved| {
                        scoped.ids().iter().any(|id| approved.get(id).is_none())
                    })
                })
                .cloned(),
        );
        accounted &= *all;
    }
    let scope = holds
        .first()
        .map_or(RunScope::Complete, |reason| RunScope::Open(reason.clone()));
    (scope, holds, accounted)
}

/// The verdict and scope of one run, with its proof when it passes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOutcome {
    status: Conformity,
    pass: Option<RunPass>,
    scope: RunScope,
    holds: Vec<Reason>,
    holds_complete: bool,
}

impl RunOutcome {
    /// The verdict of the run.
    pub fn status(&self) -> Conformity {
        self.status
    }

    /// The scope proof of a passing run.
    pub fn pass(&self) -> Option<&RunPass> {
        self.pass.as_ref()
    }

    /// The coverage verdict, independent of rule violations.
    pub fn observation(&self) -> Conformity {
        match self.scope {
            RunScope::Complete => Conformity::Pass,
            RunScope::Open(_) => Conformity::Unknown,
        }
    }

    /// The scope of the run and its first hold, if open.
    pub fn scope(&self) -> &RunScope {
        &self.scope
    }

    /// The scope holds and whether they account for every gap.
    pub fn scope_holds(&self) -> (&[Reason], bool) {
        (&self.holds, self.holds_complete)
    }
}

fn run_verdict(
    rules: impl IntoIterator<Item = Conformity>,
    complete: bool,
    unsupported: bool,
) -> Conformity {
    Conformity::fold(
        rules
            .into_iter()
            .chain((!complete || unsupported).then_some(Conformity::Unknown)),
    )
}

/// The rule results that the core collects for the run decision.
pub struct RunRows<'m> {
    pub(crate) rules: Vec<(&'m Model, Vec<Outcome>)>,
    pub(crate) uml: Option<(String, Result<UmlResult, Reason>)>,
    pub(crate) builtins: Option<(Inventory, RuntimeLoad<'m>)>,
    pub(crate) approvals: BTreeMap<u64, WindowApprovals>,
    pub(crate) coverage: BTreeMap<u64, (Vec<Reason>, bool)>,
}

impl<'m> RunRows<'m> {
    /// The outcomes of each model of the tree: root first, then each mount.
    pub fn rules(&self) -> &[(&'m Model, Vec<Outcome>)] {
        &self.rules
    }

    /// True when the run includes a UML comparison result.
    pub fn has_uml(&self) -> bool {
        self.uml.is_some()
    }

    /// Consume the rows into their evaluated parts for report rendering.
    #[allow(clippy::type_complexity)]
    pub fn into_parts(
        self,
    ) -> (
        Vec<(&'m Model, Vec<Outcome>)>,
        Option<(String, Result<UmlResult, Reason>)>,
        Option<(Inventory, RuntimeLoad<'m>)>,
        BTreeMap<u64, WindowApprovals>,
    ) {
        (self.rules, self.uml, self.builtins, self.approvals)
    }
}

/// One run verdict bound to the exact rule results that eval aggregated.
pub struct Evaluated<'m> {
    rows: RunRows<'m>,
    run: RunOutcome,
}

impl<'m> Evaluated<'m> {
    /// Give the presenter the finished results together.
    pub fn into_parts(self) -> (RunRows<'m>, RunOutcome) {
        (self.rows, self.run)
    }
}

/// Inputs for evaluating declared rules, UML comparison, and built-in checks.
pub struct VerificationRequest<'m, 'a> {
    /// The derived model tree, or the reason it could not be derived.
    pub models: Result<&'m ModelTree, &'a Reason>,
    /// A tree-level hold that prevents rules from passing.
    pub tree_hold: Option<&'a Reason>,
    /// A hold for excluded test sources, when active.
    pub test_scope: Option<&'a Reason>,
    /// Optional UML target id and declared target to compare.
    pub uml: Option<(String, &'a UmlTarget)>,
    /// Optional fixed runtime load rule for built-in checks.
    pub fixed: Option<&'a FixedRuntimeLoadRule>,
}

impl<'m, 'a> VerificationRequest<'m, 'a> {
    /// Construct a verification request over a derived model tree with no extra holds or options.
    pub fn for_tree(tree: &'m ModelTree) -> Self {
        Self {
            models: Ok(tree),
            tree_hold: None,
            test_scope: None,
            uml: None,
            fixed: None,
        }
    }
}

/// Inputs for folding evaluated rule rows into a run verdict and proof.
pub struct RunDecisionRequest<'m, 'a> {
    /// The evaluated rule, UML, and built-in check rows.
    pub rows: RunRows<'m>,
    /// The derived model tree, or the reason it could not be derived.
    pub models: Result<&'a ModelTree, &'a Reason>,
    /// True when a contract-level gap prevents a passing run.
    pub contract_gap: bool,
    /// Named check holds supplied by the core.
    pub named_checks: &'a BTreeMap<String, Reason>,
    /// A hold for excluded test sources, when active.
    pub test_scope: Option<&'a Reason>,
}

/// Decide a run and keep the rule results that supplied its verdict. A PASS requires a proof
/// from the observed model.
pub fn decide_run<'m>(
    request: RunDecisionRequest<'m, '_>,
) -> Result<Evaluated<'m>, Option<RunGap>> {
    let RunDecisionRequest {
        rows,
        models,
        contract_gap,
        named_checks,
        test_scope,
    } = request;
    let (scope, holds, holds_complete) = run_scope(models, test_scope, &rows);
    let complete = matches!(scope, RunScope::Complete);
    let outcomes = || rows.rules.iter().flat_map(|(_, outcomes)| outcomes);
    let uml = rows.uml.iter().map(|(_, outcome)| {
        outcome
            .as_ref()
            .map_or(Conformity::Unknown, |outcome| outcome.result.conformity())
    });
    let builtins = rows
        .builtins
        .iter()
        .flat_map(|(inventory, load)| [&inventory.result, &load.result])
        .map(RuleResult::conformity);
    let rules = outcomes()
        .map(Outcome::result)
        .map(RuleResult::conformity)
        .chain(uml)
        .chain(builtins);
    let status = run_verdict(rules, complete, contract_gap || !named_checks.is_empty());
    let pass = match status {
        Conformity::Pass | Conformity::ConditionalPass => {
            let decisions = outcomes().map(Outcome::decision);
            Some(pass_run(models.map_err(|_| None)?, decisions).map_err(Some)?)
        }
        Conformity::Unknown | Conformity::Fail => None,
    };
    let run = RunOutcome {
        status,
        pass,
        scope,
        holds,
        holds_complete,
    };
    Ok(Evaluated { rows, run })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Conformity::*;

    #[test]
    fn a_missing_model_does_not_hide_a_test_scope_hold() {
        let missing = Reason::MissingInput(archkeel_model::Input::Reply);
        let test = Reason::NotComplete(Cause::Runtime);
        let rows = crate::evaluate_verification(VerificationRequest {
            models: Err(&missing),
            tree_hold: None,
            test_scope: Some(&test),
            uml: None,
            fixed: None,
        });
        let (scope, holds, complete) = run_scope(Err(&missing), Some(&test), &rows);
        assert_eq!(scope, RunScope::Open(missing.clone()));
        assert_eq!(holds, [missing, test]);
        assert!(!complete);
    }

    #[test]
    fn a_run_takes_the_strongest_finding() {
        assert_eq!(run_verdict([Fail], false, true), Fail);
        assert_eq!(run_verdict([ConditionalPass], false, false), Unknown);
        assert_eq!(run_verdict([Pass], true, true), Unknown);
        assert_eq!(
            run_verdict([Pass, ConditionalPass], true, false),
            ConditionalPass
        );
        assert_eq!(run_verdict([Pass], true, false), Pass);
        let held = Reason::NoSubjects;
        let fail = crate::decide::hold_pass(crate::Decision::fail(), Some(&held));
        assert_eq!(Conformity::from(fail.verdict()), Fail);
        let unknown = crate::Decision::unknown(archkeel_model::Cause::Runtime.into());
        let unknown = crate::decide::hold_pass(unknown, Some(&held));
        assert_eq!(
            unknown.reason(),
            Some(&archkeel_model::Cause::Runtime.into())
        );
    }
}
