// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join published rule rows without reading a serialized frame.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::head::RuleVerdict;
use crate::run_scope::{RuleHold, ScopeHolds};
use crate::violation_detail::ViolationDetail;
use crate::why::WhyUnknown;
use archkeel_eval::{RejectedApproval, WindowApprovals, WindowDecision};
use archkeel_model::{Model, Window, WindowComponent};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct PublishedWindow {
    #[serde(flatten)]
    pub(crate) observed: Window,
    pub(crate) component: ComponentAssignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) approval: Option<WindowDecision>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rejected_approvals: Vec<RejectedApproval>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ComponentAssignment {
    Assigned {
        component_id: String,
        contract_digest: String,
        module_fact_id: String,
        evidence: String,
    },
    Unresolved,
}

impl PublishedWindow {
    pub(crate) fn of(observed: Window, model: &Model, approvals: &WindowApprovals) -> Self {
        let component = match model.window_component(&observed) {
            WindowComponent::Assigned {
                component_id,
                module_fact_id,
                evidence,
            } => ComponentAssignment::Assigned {
                component_id: component_id.to_owned(),
                contract_digest: model.contract().digest().as_text().to_owned(),
                module_fact_id: module_fact_id.to_owned(),
                evidence: evidence.to_owned(),
            },
            WindowComponent::Unresolved => ComponentAssignment::Unresolved,
        };
        let approval = approvals.get(&observed.id).cloned();
        let rejected_approvals = approvals.rejected(&observed.id).to_vec();
        Self {
            observed,
            component,
            approval,
            rejected_approvals,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct InventoryCoverage {
    pub(crate) count: usize,
    pub(crate) complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct RuleWindows {
    pub(crate) count: usize,
    pub(crate) ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct PatternCoverage {
    pub(crate) expected: usize,
    pub(crate) accepted: RuleWindows,
}

/// The published verdict and evidence rows indexed by rule ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct RulePublication {
    pub(crate) rules: BTreeMap<String, (String, RuleVerdict)>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) windows: BTreeMap<String, Vec<PublishedWindow>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) window_inventory: BTreeMap<String, InventoryCoverage>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rule_windows: BTreeMap<String, RuleWindows>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rule_holds: BTreeMap<String, Vec<RuleHold>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) window_patterns: BTreeMap<String, BTreeMap<String, PatternCoverage>>,
    pub(crate) explained: BTreeMap<String, String>,
    pub(crate) violations: BTreeMap<String, usize>,
    pub(crate) details: BTreeMap<String, Vec<ViolationDetail>>,
    pub(crate) unknown_kinds: BTreeMap<String, WhyUnknown>,
    pub(crate) beyond: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) scope_holds: BTreeMap<String, ScopeHolds>,
    #[serde(flatten)]
    pub(crate) premises: crate::assumed::Premises,
}

fn extend<T>(target: &mut BTreeMap<String, T>, source: BTreeMap<String, T>) -> Result<(), String> {
    for (rule, value) in source {
        if target.insert(rule.clone(), value).is_some() {
            return Err(format!("system: two parts name the rule {rule}"));
        }
    }
    Ok(())
}

impl RulePublication {
    /// The rule IDs of a part.
    pub fn rule_ids(&self) -> impl Iterator<Item = &String> {
        self.rules.keys()
    }

    /// Eval supplied an explanation for a rule that it could not decide.
    pub fn has_explanation(&self) -> bool {
        !self.explained.is_empty()
    }

    /// Join rows whose rule IDs belong to one system part each.
    pub fn add_part(&mut self, part: Self) -> Result<(), String> {
        extend(&mut self.rules, part.rules)?;
        extend(&mut self.windows, part.windows)?;
        extend(&mut self.window_inventory, part.window_inventory)?;
        extend(&mut self.rule_windows, part.rule_windows)?;
        extend(&mut self.rule_holds, part.rule_holds)?;
        extend(&mut self.window_patterns, part.window_patterns)?;
        extend(&mut self.explained, part.explained)?;
        extend(&mut self.violations, part.violations)?;
        extend(&mut self.details, part.details)?;
        extend(&mut self.unknown_kinds, part.unknown_kinds)?;
        extend(&mut self.beyond, part.beyond)?;
        extend(&mut self.scope_holds, part.scope_holds)?;
        self.premises.add_part(part.premises);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use archkeel_model::Reason;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_system_preserves_a_failed_rules_hold_and_rejects_duplicate_rules() {
        let mut part = RulePublication::default();
        let rule = "LIMIT".to_owned();
        part.rules.insert(
            rule.clone(),
            ("forbidden_construct".to_owned(), RuleVerdict::Fail),
        );
        part.violations.insert(rule.clone(), 1);
        part.explained
            .insert("R1".to_owned(), "the profile cannot decide R1".to_owned());
        part.rule_holds.insert(
            rule,
            vec![RuleHold::of(&Reason::TooManyRows("construct work"))],
        );
        let mut system = RulePublication::default();
        system.add_part(part.clone()).unwrap();
        let published = json!(system);
        assert_eq!(published["rules"]["LIMIT"][1], "FAIL");
        assert_eq!(published["violations"]["LIMIT"], 1);
        assert_eq!(published["explained"]["R1"], "the profile cannot decide R1");
        assert!(published["rule_holds"]["LIMIT"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("construct work"));
        assert!(system.add_part(part).is_err());
    }
}
