// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdicts of the two built-in rows: the fixed runtime load rule and the window inventory.
//! Only `eval` makes a FAIL or an UNKNOWN (AD-2260, rule 13). The model mints the PASS.

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_model::{Cause, Decision, FixedRuntimeLoad, ModelTree, Reason, Verdict, Window};

fn contract_hold(decision: Decision, hold: Option<&str>) -> Decision {
    match (decision.verdict(), hold) {
        (Verdict::Pass(_), Some(why)) => {
            Decision::unknown(Cause::ContractHold(why.to_owned()).into())
        }
        _ => decision,
    }
}

/// The decision of the fixed runtime load rule and the observed loads that fail it.
pub fn fixed_runtime_load<'m>(
    models: Result<&'m ModelTree, &Reason>,
    rule: &FixedRuntimeLoadRule,
    hold: Option<&str>,
) -> (Decision, &'m [FixedRuntimeLoad]) {
    let tree = match models {
        Ok(tree) => tree,
        Err(reason) => return (Decision::unknown(reason.clone()), &[]),
    };
    let model = tree.root();
    let loads = model.graph().fixed_runtime_loads();
    if !loads.is_empty() {
        return (Decision::fail(), loads);
    }
    if let Some(reason) = model.runtime_load_hold() {
        return (Decision::unknown(reason), loads);
    }
    let decision = model
        .prove_layout(rule.id())
        .unwrap_or_else(Decision::unknown);
    (contract_hold(decision, hold), loads)
}

/// The window inventory: every finding, whether the inventory is complete, and the decision.
pub struct Inventory {
    /// FAIL for an open window, UNKNOWN for an incomplete inventory, else the PASS of the model.
    pub decision: Decision,
    /// Every window of the run.
    pub findings: Vec<Window>,
    /// The inventory is complete.
    pub complete: bool,
}

/// Decide the window inventory of the root model.
pub fn windows_accepted(
    models: Result<&ModelTree, &Reason>,
    rule: &FixedRuntimeLoadRule,
    hold: Option<&str>,
) -> Result<Inventory, Box<Decision>> {
    let tree = models.map_err(|reason| Box::new(Decision::unknown(reason.clone())))?;
    let model = tree.root();
    let findings = model.window_findings();
    let proof = model.prove_window_inventory(rule);
    let complete = proof.is_ok();
    // An open window is a FAIL, whatever the inventory says.
    let decision = if findings.iter().any(|window| window.approval.is_none()) {
        Decision::fail()
    } else {
        proof.unwrap_or_else(Decision::unknown)
    };
    Ok(Inventory {
        decision: contract_hold(decision, hold),
        findings,
        complete,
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
