// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdicts of the two built-in rows: the fixed runtime load rule and the window inventory.
//! Eval decides from the model's coverage and findings (AD-2260, rule 13).

use std::collections::BTreeSet;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::indirect_calls::IndirectCall;
use archkeel_model::{
    indirect_anchor, Cause, FixedRuntimeLoad, Model, ModelTree, Reason, Window, WindowDecision,
};

use crate::decide::{Conformity, RuleResult};
use crate::verdict::{Decision, Verdict};

fn contract_hold(decision: Decision, hold: Option<&str>) -> Decision {
    match (decision.verdict(), hold) {
        (Verdict::Pass(_), Some(why)) => {
            Decision::unknown(Cause::ContractHold(why.to_owned()).into())
        }
        _ => decision,
    }
}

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
    hold: Option<&str>,
) -> RuntimeLoad<'m> {
    let tree = match models {
        Ok(tree) => tree,
        Err(reason) => {
            return RuntimeLoad {
                decision: Decision::unknown(reason.clone()),
                result: RuleResult::new(Conformity::Unknown),
                loads: &[],
            }
        }
    };
    let model = tree.root();
    let loads = model.graph().fixed_runtime_loads();
    let decision = if !loads.is_empty() {
        Decision::fail()
    } else if let Some(reason) = model.runtime_load_hold() {
        Decision::unknown(reason)
    } else {
        contract_hold(Decision::from_scope(model.prove_layout(rule.id())), hold)
    };
    let result =
        RuleResult::new(decision.verdict().into()).linked(model, model.runtime_load_windows());
    RuntimeLoad {
        decision,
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
    hold: Option<&str>,
) -> Inventory {
    let tree = match models {
        Ok(tree) => tree,
        Err(reason) => {
            return Inventory {
                decision: Decision::unknown(reason.clone()),
                result: RuleResult::new(Conformity::Unknown),
                findings: None,
                complete: false,
            }
        }
    };
    let model = tree.root();
    let findings = model.window_findings();
    let proof = model.prove_window_inventory(rule);
    let complete = proof.is_ok();
    // An open window is a FAIL, whatever the inventory says.
    let decision = if open_windows(&findings).next().is_some() {
        Decision::fail()
    } else {
        Decision::from_scope(proof)
    };
    let decision = contract_hold(decision, hold);
    let result = RuleResult::new(decision.verdict().into())
        .approved(
            findings
                .iter()
                .filter_map(|window| window.approval.as_ref()),
        )
        .with_declared(|| model.page_load_premise().into_iter().collect());
    Inventory {
        decision,
        result,
        findings: Some(findings),
        complete,
    }
}

/// The comparison verdict for the production Rust call inventory.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
enum IndirectVerdict {
    Pass,
    #[serde(rename = "CONDITIONAL_PASS")]
    ConditionalPass,
    Fail,
    Unknown,
}

/// The Rust windows observed by rustc, before this inventory replaces holder reach.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct IndirectReport {
    verdict: IndirectVerdict,
    complete: bool,
    milliseconds: Option<u64>,
    external_sites: u64,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    premise_ids: BTreeSet<String>,
    windows: Vec<IndirectWindow>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
struct IndirectWindow {
    #[serde(flatten)]
    call: IndirectCall,
    anchor: String,
    approval: Option<WindowDecision>,
}

/// Report the compiler inventory with the same site approvals as the window rule.
pub fn indirect_report(model: &Model) -> Option<IndirectReport> {
    let inventory = model.rust_indirect_calls()?;
    let windows: Vec<_> = inventory
        .sites
        .iter()
        .map(|call| {
            let anchor = indirect_anchor(&call.site).unwrap_or_default();
            let id = format!("INDIRECT-{anchor}");
            IndirectWindow {
                call: call.clone(),
                approval: model.window(&id).and_then(|window| window.approval.clone()),
                anchor,
            }
        })
        .collect();
    let verdict = if windows
        .iter()
        .any(|row| row.call.runtime_site.is_some() && row.approval.is_none())
    {
        IndirectVerdict::Fail
    } else if !inventory.complete {
        IndirectVerdict::Unknown
    } else if windows.is_empty() {
        IndirectVerdict::Pass
    } else {
        IndirectVerdict::ConditionalPass
    };
    let premise_ids = windows
        .iter()
        .filter_map(|row| Some(row.approval.as_ref()?.premise_id.clone()))
        .collect();
    Some(IndirectReport {
        verdict,
        complete: inventory.complete,
        milliseconds: inventory.milliseconds,
        external_sites: inventory.external_sites,
        premise_ids,
        windows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contract_hold_does_not_hide_a_failure_or_replace_an_unknown() {
        let failure = contract_hold(Decision::fail(), Some("missing contract"));
        assert!(matches!(failure.verdict(), Verdict::Fail));
        let unknown = contract_hold(
            Decision::unknown(Cause::Runtime.into()),
            Some("missing contract"),
        );
        assert_eq!(unknown.reason(), Some(&Reason::from(Cause::Runtime)));
    }
}
