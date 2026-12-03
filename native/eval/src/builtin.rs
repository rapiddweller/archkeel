// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdicts of the two built-in rows: the fixed runtime load rule and the window inventory.
//! Eval decides from the model's coverage and findings (AD-2260, rule 13).

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::envelope::CollectionState;
use archkeel_model::{Cause, Doubt, FixedRuntimeLoad, Model, ModelTree, Reason, Scoped, Window};

use crate::decide::{hold_pass, Conformity, RuleResult};
use crate::proof::{Scope, State};
use crate::verdict::Decision;
use crate::window_approval::WindowApprovals;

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
    models: Result<&(&'m ModelTree, Scope), &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
) -> RuntimeLoad<'m> {
    let (tree, scope) = match models {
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
    let graph = model.graph();
    let (windows, unresolved): (Vec<_>, Vec<_>) = graph
        .observed()
        .runtime_load_gaps()
        .iter()
        .cloned()
        .partition(|id| graph.windows().contains_key(id));
    let load_hold = Scoped::of(unresolved, vec![Doubt::RuntimeLoad])
        .map(|scoped| Reason::from(Cause::ScopedGaps(scoped)));
    let layout_hold = layout_hold(scope);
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
    let (result, window_hold) = result.linked(approvals, windows);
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
    models: Result<&(&ModelTree, Scope), &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
) -> Inventory {
    let (tree, scope) = match models {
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
    let findings: Vec<_> = model.windows().cloned().collect();
    let open_ids: std::collections::BTreeSet<_> = findings
        .iter()
        .filter(|window| approvals.get(&window.id).is_none())
        .map(|window| window.id.clone())
        .collect();
    let holds = inventory_holds(model, scope);
    let complete = holds.is_empty() && test_scope.is_none();
    // An open window is a FAIL, whatever the inventory says.
    let decision = if !open_ids.is_empty() {
        Decision::fail()
    } else if let Some(reason) = holds.first().or(test_scope) {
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
    result.add_holds(holds.into_iter().chain(test_scope.cloned()));
    Inventory {
        decision: crate::decide::hold_pass(decision, result.holds().first()),
        result,
        findings: Some(findings),
        complete,
        open_ids,
    }
}

fn layout_hold(scope: &Scope) -> Option<Reason> {
    match &scope.layout {
        State::Complete => None,
        State::Incomplete(reason) => Some(reason.clone()),
        State::Unread(part) => Some(part.clone().into()),
    }
}

fn inventory_holds(model: &Model, scope: &Scope) -> Vec<Reason> {
    let graph = model.graph();
    let gaps = graph
        .coverage_gaps()
        .iter()
        .filter(|gap| gap.window_inventory_incomplete)
        .map(|gap| gap.id.clone())
        .collect();
    let scoped = Scoped::of(gaps, vec![Doubt::WindowInventory])
        .map(|scoped| Cause::ScopedGaps(scoped).into());
    let collection = match model.window_collection() {
        Some(CollectionState::Complete) if graph.linked() => None,
        Some(CollectionState::Complete) => {
            Some("the saved inventory does not establish linked coverage")
        }
        Some(CollectionState::Partial) => Some("the producer reports partial window collection"),
        Some(CollectionState::Unsupported) => {
            Some("the producer does not support window collection")
        }
        Some(CollectionState::NotRequested) => Some("window collection was not requested"),
        None => Some("the producer did not state window collection coverage"),
    };
    model
        .page_load_hold()
        .into_iter()
        .chain(scoped)
        .chain(layout_hold(scope))
        .chain((!graph.observed().inventory_complete()).then(|| {
            Cause::Receipt("the collector did not read and parse each selected file").into()
        }))
        .chain(graph.observed().indirect_inventory_incomplete().then(|| {
            Cause::Receipt("the Rust production build did not enumerate every indirect call site")
                .into()
        }))
        .chain(collection.map(|detail| Cause::Receipt(detail).into()))
        .collect()
}
