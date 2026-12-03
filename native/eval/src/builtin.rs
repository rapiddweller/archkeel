// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdicts of the two built-in rows: the fixed runtime load rule and the window inventory.
//! Eval decides from the model's coverage and findings (AD-2260, rule 13).

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_model::{FixedRuntimeLoad, ModelTree, Reason, Window};

use crate::decide::{hold_pass, Conformity, RuleResult};
use crate::verdict::Decision;

/// The fixed runtime load rule and its observed loads.
pub struct RuntimeLoad<'m> {
    /// The decision, including the reason of an UNKNOWN.
    pub decision: Decision,
    /// The verdict and its evidence.
    pub result: RuleResult,
    /// The observed loads that fail the rule.
    pub loads: &'m [FixedRuntimeLoad],
}

/// Decide the fixed runtime load rule.
pub fn fixed_runtime_load<'m>(
    models: Result<&'m ModelTree, &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
) -> RuntimeLoad<'m> {
    let tree = match models {
        Ok(tree) => tree,
        Err(reason) => {
            let mut result = RuleResult::new(Conformity::Unknown);
            result.add_holds([reason.clone()]);
            return RuntimeLoad {
                decision: Decision::unknown(reason.clone()),
                result,
                loads: &[],
            };
        }
    };
    let model = tree.root();
    let loads = model.graph().fixed_runtime_loads();
    let load_hold = model.runtime_load_hold();
    let layout = model.prove_layout(rule.id());
    let layout_hold = layout.as_ref().err().cloned();
    let decision = if !loads.is_empty() {
        Decision::fail()
    } else if let Some(reason) = &load_hold {
        Decision::unknown(reason.clone())
    } else {
        hold_pass(Decision::from_scope(layout), test_scope)
    };
    let mut result = RuleResult::new(decision.verdict().into());
    result.add_holds(
        load_hold
            .into_iter()
            .chain(layout_hold)
            .chain(test_scope.cloned()),
    );
    let (result, window_hold) = result.linked(model, model.runtime_load_windows());
    RuntimeLoad {
        decision: hold_pass(decision, window_hold.as_ref()),
        result,
        loads,
    }
}

/// The window inventory: every finding, whether the inventory is complete, and the decision.
pub struct Inventory {
    /// FAIL for an open window, UNKNOWN for an incomplete inventory, else PASS.
    pub decision: Decision,
    /// The verdict and its evidence.
    pub result: RuleResult,
    /// Every window of the run, when the model was read.
    pub findings: Option<Vec<Window>>,
    /// The inventory is complete.
    pub complete: bool,
}

impl Inventory {
    /// The unapproved windows that violate the inventory rule.
    pub fn violations(&self) -> impl Iterator<Item = &Window> {
        self.findings
            .iter()
            .flat_map(|findings| open_windows(findings))
    }
}

fn open_windows(findings: &[Window]) -> impl Iterator<Item = &Window> {
    findings.iter().filter(|window| window.approval.is_none())
}

/// Decide the window inventory of the root model.
pub fn windows_accepted(
    models: Result<&ModelTree, &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
) -> Inventory {
    let tree = match models {
        Ok(tree) => tree,
        Err(reason) => {
            let mut result = RuleResult::new(Conformity::Unknown);
            result.add_holds([reason.clone()]);
            return Inventory {
                decision: Decision::unknown(reason.clone()),
                result,
                findings: None,
                complete: false,
            };
        }
    };
    let model = tree.root();
    let findings = model.window_findings();
    let proof = model.prove_window_inventory(rule);
    let coverage_hold = proof.as_ref().err().cloned();
    let complete = proof.is_ok() && test_scope.is_none();
    // An open window is a FAIL, whatever the inventory says.
    let decision = if open_windows(&findings).next().is_some() {
        Decision::fail()
    } else {
        Decision::from_scope(proof)
    };
    let decision = hold_pass(decision, test_scope);
    let mut result = RuleResult::new(decision.verdict().into())
        .approved(
            findings
                .iter()
                .filter_map(|window| window.approval.as_ref()),
        )
        .with_declared(|| model.page_load_premise().into_iter().collect());
    result.add_holds(coverage_hold.into_iter().chain(test_scope.cloned()));
    Inventory {
        decision,
        result,
        findings: Some(findings),
        complete,
    }
}
