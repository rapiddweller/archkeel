// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdicts of the two built-in rows: the fixed runtime load rule and the window inventory.
//! Eval decides from the model's coverage and findings (AD-2260, rule 13).

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::envelope::CollectionState;
use archkeel_model::{Cause, Doubt, FixedRuntimeLoad, Graph, Model, Reason, Scoped, Window};

use crate::decide::{Conformity, RuleResult};
use crate::proof::Scope;
use crate::window_approval::WindowApprovals;

const UNSUPPORTED_WINDOWS: &str = "the producer does not support window collection";

/// The fixed runtime load rule and its observed loads.
pub struct RuntimeLoad<'m> {
    /// The verdict and its evidence.
    pub result: RuleResult,
    /// The observed loads that fail the rule.
    pub loads: &'m [FixedRuntimeLoad],
}

/// Decide the fixed runtime load rule.
pub(crate) fn fixed_runtime_load<'m>(
    models: Result<&(&'m Model, Scope), &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
) -> RuntimeLoad<'m> {
    let (model, scope) = match models {
        Ok(pair) => pair,
        Err(reason) => {
            let mut result = RuleResult::new(Conformity::Unknown);
            result.add_holds(std::iter::once(reason.clone()).chain(test_scope.cloned()));
            return RuntimeLoad { result, loads: &[] };
        }
    };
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
    let mut layout_holds = layout_holds(model, scope);
    if model.window_collection(None) == Some(CollectionState::Unsupported) {
        layout_holds.push(Cause::Receipt(UNSUPPORTED_WINDOWS).into());
    }
    let mut result = if !loads.is_empty() {
        RuleResult::new(Conformity::Fail)
    } else if load_hold.is_some() || !layout_holds.is_empty() || test_scope.is_some() {
        RuleResult::new(Conformity::Unknown)
    } else {
        RuleResult::pass(model, &rule.id())
    };
    result.add_holds(
        load_hold
            .into_iter()
            .chain(layout_holds)
            .chain(test_scope.cloned()),
    );
    let result = result.linked(approvals, windows);
    RuntimeLoad { result, loads }
}

/// The window inventory: every finding, whether the inventory is complete, and the verdict.
pub struct Inventory {
    /// The verdict and its evidence.
    pub result: RuleResult,
    /// Every window of the run, when the model was read.
    pub findings: Option<Vec<Window>>,
    /// The inventory is complete.
    pub complete: bool,
    /// Open sites with a measured effect outside the binding scope.
    pub observations: Vec<String>,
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

/// Decide the window inventory of the model.
pub(crate) fn windows_accepted(
    models: Result<&(&Model, Scope), &Reason>,
    rule: &FixedRuntimeLoadRule,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
    holds: Vec<Reason>,
) -> Inventory {
    let (model, scope) = match models {
        Ok(pair) => pair,
        Err(reason) => {
            let mut result = RuleResult::new(Conformity::Unknown);
            result.add_holds(std::iter::once(reason.clone()).chain(test_scope.cloned()));
            return Inventory {
                result,
                findings: None,
                complete: false,
                observations: Vec::new(),
                open_ids: Default::default(),
            };
        }
    };
    let findings: Vec<_> = model.windows().cloned().collect();
    let open_ids: std::collections::BTreeSet<_> = findings
        .iter()
        .filter(|window| approvals.get(&window.id).is_none())
        .map(|window| window.id.clone())
        .collect();
    let complete = holds.is_empty();
    let mut observations = Vec::new();
    let mut open_ids = open_ids;
    let mut holds = holds;
    if crate::selection::structural(model.contract()) {
        // Preserve the full inventory. Only a measured, disjoint effect can be
        // excluded. A missing effect, loader or pair still needs a decision.
        observations.extend(open_ids.intersection(&scope.outside_effects).cloned());
        let unresolved = open_ids.difference(&scope.outside_effects).cloned();
        if let Some(scoped) = Scoped::of(unresolved.collect(), vec![Doubt::RuntimeEffect]) {
            holds.push(Cause::ScopedGaps(scoped).into());
        }
        open_ids.clear();
    }
    let mut result = if !open_ids.is_empty() {
        RuleResult::new(Conformity::Fail)
    } else if !complete {
        RuleResult::new(Conformity::Unknown)
    } else {
        RuleResult::pass(model, &rule.windows_id())
    };
    result = result
        .approved(
            findings
                .iter()
                .filter_map(|window| approvals.get(&window.id)),
        )
        .with_declared(crate::premises::page_load(model).into_iter().collect());
    result.add_holds(holds);
    Inventory {
        result,
        findings: Some(findings),
        complete,
        observations,
        open_ids,
    }
}

fn layout_holds(model: &Model, scope: &Scope) -> Vec<Reason> {
    scope.layout_holds(model)
}

pub(crate) fn inventory_holds(
    model: &Model,
    scope: &Scope,
    test_scope: Option<&Reason>,
) -> Vec<Reason> {
    crate::gap_effects::page_load_hold(model)
        .into_iter()
        .chain(graph_holds(
            model.graph(),
            model.window_collection(None),
            layout_holds(model, scope),
        ))
        .chain(test_scope.cloned())
        .collect()
}

/// The language parts whose own window inventory is open, with the causes. A gap in one part says nothing
/// about the sites that the producer of another part listed.
pub(crate) fn open_parts(
    model: &Model,
    scope: &Scope,
    test_scope: Option<&Reason>,
) -> Vec<(String, Vec<Reason>)> {
    let parts = model.graph().evidence_all();
    let open = parts.into_iter().map(|part| {
        let profile = part.settings().profile_name();
        let page_load = part
            .observed()
            .has_page_loads()
            .then(|| crate::gap_effects::page_load_hold(model))
            .flatten();
        let holds: Vec<_> = page_load
            .into_iter()
            .chain(graph_holds(
                part,
                model.window_collection(Some(profile)),
                scope.evidence_holds(model, &[part]),
            ))
            .chain(test_scope.cloned())
            .collect();
        (profile.to_owned(), holds)
    });
    open.filter(|(_, holds)| !holds.is_empty()).collect()
}

fn graph_holds(
    graph: &Graph,
    windows: Option<CollectionState>,
    layout: Vec<Reason>,
) -> impl Iterator<Item = Reason> {
    let gaps = graph
        .coverage_gaps()
        .iter()
        .filter(|gap| gap.window_inventory_incomplete)
        .map(|gap| gap.id.clone())
        .collect();
    let scoped = Scoped::of(gaps, vec![Doubt::WindowInventory])
        .map(|scoped| Cause::ScopedGaps(scoped).into());
    let collection = match windows {
        Some(CollectionState::Complete) if graph.linked() => None,
        Some(CollectionState::Complete) => {
            Some("the saved inventory does not establish linked coverage")
        }
        Some(CollectionState::Partial) => Some("the producer reports partial window collection"),
        Some(CollectionState::Unsupported) => Some(UNSUPPORTED_WINDOWS),
        Some(CollectionState::NotRequested) => Some("window collection was not requested"),
        None => Some("the producer did not state window collection coverage"),
    };
    scoped
        .into_iter()
        .chain(layout)
        .chain((!graph.observed().inventory_complete()).then(|| {
            Cause::Receipt("the collector did not read and parse each selected file").into()
        }))
        .chain(graph.observed().indirect_inventory_incomplete().then(|| {
            Cause::Receipt("the Rust compiler analysis did not enumerate every indirect call site")
                .into()
        }))
        .chain(collection.map(|detail| Cause::Receipt(detail).into()))
}
