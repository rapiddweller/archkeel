// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdicts of the two built-in rows: the fixed runtime load rule and the window inventory.
//! Eval decides from the model's coverage and findings (AD-2260, rule 13).

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::envelope::CollectionState;
use archkeel_model::{Cause, FixedRuntimeLoad, ModelTree, Reason, Window};

use crate::decide::{hold_pass, Conformity, RuleResult};
use crate::verdict::Decision;
use crate::WindowApprovals;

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
pub(crate) fn fixed_runtime_load<'m>(
    models: Result<&'m ModelTree, &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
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
    let layout_hold = model.layout_hold();
    let decision = if !loads.is_empty() {
        Decision::fail()
    } else if let Some(reason) = load_hold.as_ref().or(layout_hold.as_ref()).or(test_scope) {
        Decision::unknown(reason.clone())
    } else {
        Decision::pass(model, &rule.id())
    };
    let mut result = RuleResult::new(decision.verdict().into());
    result.add_holds(
        load_hold
            .into_iter()
            .chain(layout_hold)
            .chain(test_scope.cloned()),
    );
    let (result, window_hold) = result.linked(approvals, model.runtime_load_windows());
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
    open_ids: std::collections::BTreeSet<String>,
}

impl Inventory {
    /// The unapproved windows that violate the inventory rule.
    pub fn violations(&self) -> impl Iterator<Item = &Window> {
        self.findings
            .iter()
            .flatten()
            .filter(|window| self.open_ids.contains(&window.id))
    }
}

/// Decide the window inventory of the root model.
pub(crate) fn windows_accepted(
    models: Result<&ModelTree, &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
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
                open_ids: Default::default(),
            };
        }
    };
    let model = tree.root();
    let findings = model.window_findings();
    let open_ids: std::collections::BTreeSet<_> = findings
        .iter()
        .filter(|window| approvals.get(&window.id).is_none())
        .map(|window| window.id.clone())
        .collect();
    let coverage_hold = model.window_inventory_hold().or_else(|| {
        let detail = match model.window_collection() {
            Some(CollectionState::Complete) if model.graph().linked() => return None,
            Some(CollectionState::Complete) => {
                "the saved inventory does not establish linked coverage"
            }
            Some(CollectionState::Partial) => "the producer reports partial window collection",
            Some(CollectionState::Unsupported) => "the producer does not support window collection",
            Some(CollectionState::NotRequested) => "window collection was not requested",
            None => "the producer did not state window collection coverage",
        };
        Some(Cause::Receipt(detail).into())
    });
    let complete = coverage_hold.is_none() && test_scope.is_none();
    // An open window is a FAIL, whatever the inventory says.
    let decision = if !open_ids.is_empty() {
        Decision::fail()
    } else if let Some(reason) = coverage_hold.as_ref().or(test_scope) {
        Decision::unknown(reason.clone())
    } else {
        Decision::pass(model, &rule.windows_id())
    };
    let mut result = RuleResult::new(decision.verdict().into())
        .approved(
            findings
                .iter()
                .filter_map(|window| approvals.get(&window.id)),
        )
        .with_declared(|| crate::premises::page_load(model).into_iter().collect());
    result.add_holds(coverage_hold.into_iter().chain(test_scope.cloned()));
    Inventory {
        decision,
        result,
        findings: Some(findings),
        complete,
        open_ids,
    }
}
