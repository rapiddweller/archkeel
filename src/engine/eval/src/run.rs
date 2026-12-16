// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide runs and systems from the results of their rules and parts.

use std::collections::BTreeMap;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::data::file_sizes::FileSizes;
use archkeel_model::{Cause, Model, Reason, UmlTarget, Unsupported};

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
    model: Result<&Model, &Reason>,
    test_scope: Option<&Reason>,
    rows: &RunRows<'_>,
) -> (RunScope, Vec<Reason>, bool) {
    let model = match model {
        Ok(model) => model,
        Err(reason) => {
            let mut holds = vec![reason.clone()];
            holds.extend(test_scope.filter(|test| *test != reason).cloned());
            return (RunScope::Open(reason.clone()), holds, false);
        }
    };
    let mut holds: Vec<_> = test_scope.into_iter().cloned().collect();
    let mut accounted = true;
    if let Some((reasons, all)) = rows.coverage.get(&model.serial()) {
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
    } else {
        holds.push(Cause::Receipt("the verification did not evaluate this scope").into());
        accounted = false;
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
    no_rules: Option<Reason>,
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

    /// The scope of the run and its first hold, if open.
    pub fn scope(&self) -> &RunScope {
        &self.scope
    }

    /// The scope holds and whether they account for every gap.
    pub fn scope_holds(&self) -> (&[Reason], bool) {
        (&self.holds, self.holds_complete)
    }

    /// The `Unsupported::NoRules` contract gap when eval detected zero decided rules or UML targets.
    pub fn no_rules(&self) -> Option<&Reason> {
        self.no_rules.as_ref()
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
    .unwrap_or(Conformity::Unknown)
}

/// The rule results that the core collects for the run decision.
pub struct RunRows<'m> {
    pub(crate) engineering: Result<Vec<crate::EngineeringObservation<'m>>, Reason>,
    pub(crate) rules: Vec<Outcome>,
    pub(crate) uml: Option<(String, Result<UmlResult, Reason>)>,
    pub(crate) builtins: Option<(Inventory, RuntimeLoad<'m>)>,
    pub(crate) approvals: BTreeMap<u64, WindowApprovals>,
    pub(crate) coverage: BTreeMap<u64, (Vec<Reason>, bool)>,
}

impl<'m> RunRows<'m> {
    /// Observations outside the run verdict and its proof.
    pub fn engineering(&self) -> Result<&[crate::EngineeringObservation<'m>], &Reason> {
        self.engineering.as_deref()
    }

    /// The rule outcomes, including independent findings when the model is missing.
    pub fn rules(&self) -> &[Outcome] {
        &self.rules
    }

    /// True when the run includes a UML comparison result.
    pub fn has_uml(&self) -> bool {
        self.uml.is_some()
    }

    /// The evaluated UML target comparison, when present.
    pub fn uml(&self) -> Option<(&str, Result<&UmlResult, &Reason>)> {
        self.uml
            .as_ref()
            .map(|(id, result)| (id.as_str(), result.as_ref()))
    }

    /// The evaluated built-in window inventory and fixed runtime load results, when present.
    pub fn builtins(&self) -> Option<(&Inventory, &RuntimeLoad<'m>)> {
        self.builtins
            .as_ref()
            .map(|(inventory, load)| (inventory, load))
    }

    /// The window approvals decided for `model`.
    pub fn approvals(&self, model: &Model) -> Option<&WindowApprovals> {
        self.approvals.get(&model.serial())
    }
}

/// One run verdict bound to the exact rule results that eval aggregated.
pub struct Evaluated<'m> {
    rows: RunRows<'m>,
    run: RunOutcome,
}

impl<'m> Evaluated<'m> {
    /// The evaluated rule, UML, and built-in rows.
    pub fn rows(&self) -> &RunRows<'m> {
        &self.rows
    }

    /// The aggregated run verdict, scope, and proof.
    pub fn run(&self) -> &RunOutcome {
        &self.run
    }
}

type CheckedScan<'a> = (
    &'a archkeel_contract::Contract,
    &'a BTreeMap<String, FileSizes>,
);

/// Inputs for evaluating declared rules, UML comparison, and built-in checks.
pub struct VerificationRequest<'m, 'a> {
    /// A failed derivation retains the contract and its independent measurements by rule ID.
    pub model: Result<&'m Model, (&'a Reason, Option<CheckedScan<'a>>)>,
    /// A tree-level hold that prevents rules from passing.
    pub tree_hold: Option<&'a Reason>,
    /// A hold for excluded test sources, when active.
    pub test_scope: Option<&'a Reason>,
    /// Optional UML target id and declared target to compare.
    pub uml: Option<(String, &'a UmlTarget)>,
    /// Optional fixed runtime load rule for built-in checks.
    pub fixed: Option<&'a FixedRuntimeLoadRule>,
    /// Per-entry decisions verified by the trusted scan host for the current review commit.
    pub window_reviews: Option<&'a crate::WindowReviews>,
}

impl<'m, 'a> VerificationRequest<'m, 'a> {
    /// Construct a verification request over a derived model with no extra holds or options.
    pub fn for_model(model: &'m Model) -> Self {
        Self {
            model: Ok(model),
            tree_hold: None,
            test_scope: None,
            uml: None,
            fixed: None,
            window_reviews: None,
        }
    }
}

/// Inputs for folding evaluated rule rows into a run verdict and proof.
pub struct RunDecisionRequest<'m, 'a> {
    /// The evaluated rule, UML, and built-in check rows.
    pub rows: RunRows<'m>,
    /// The derived model, or the reason it could not be derived.
    pub model: Result<&'a Model, &'a Reason>,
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
        model,
        contract_gap,
        named_checks,
        test_scope,
    } = request;
    let (scope, holds, holds_complete) = run_scope(model, test_scope, &rows);
    let complete = matches!(scope, RunScope::Complete);
    let no_rules = (model.is_ok_and(|model| {
        crate::selection::binding_written(model.contract())
            .next()
            .is_none()
            && !model
                .default_rules()
                .iter()
                .any(|rule| matches!(rule, archkeel_contract::Rule::SignatureConformity(_)))
    }) && !contract_gap
        && !rows.has_uml()
        && named_checks.is_empty())
    .then_some(Reason::Unsupported(Unsupported::NoRules));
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
    let rules = rows
        .rules
        .iter()
        .map(Outcome::result)
        .map(RuleResult::conformity)
        .chain(uml)
        .chain(builtins);
    let status = run_verdict(
        rules,
        complete,
        contract_gap || no_rules.is_some() || !named_checks.is_empty(),
    );
    let pass = match status {
        Conformity::Pass | Conformity::ConditionalPass => {
            let results = rows.rules.iter().map(Outcome::result);
            Some(pass_run(model.map_err(|_| None)?, results).map_err(Some)?)
        }
        Conformity::Unknown | Conformity::Fail => None,
    };
    let run = RunOutcome {
        status,
        pass,
        scope,
        holds,
        holds_complete,
        no_rules,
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
            model: Err((&missing, None)),
            tree_hold: None,
            test_scope: Some(&test),
            uml: None,
            fixed: None,
            window_reviews: None,
        });
        assert!(rows.engineering().is_ok_and(|groups| groups.is_empty()));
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
        let mut fail = RuleResult::new(Fail);
        fail.add_holds([held.clone()]);
        assert_eq!(fail.conformity(), Fail);
        let mut unknown = RuleResult::new(Unknown);
        unknown.add_holds([archkeel_model::Cause::Runtime.into(), held]);
        assert_eq!(
            unknown.reason(),
            Some(&archkeel_model::Cause::Runtime.into())
        );
    }
}
