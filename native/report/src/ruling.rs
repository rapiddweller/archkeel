// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `Ruling`: the decided head of the engine frame of the core (AD-388, #1073 item 4).
//!
//! The core writes the status of a run and the verdict of each rule only through a `Ruling`.
//! `rule` is its only maker. It evaluates the model itself, so no other outcome can enter. The
//! status comes from `run_status`. A PASS status needs the run proof of the model
//! (`Scope::run_complete`). The core adds only gaps (`Named`): a gap can make a status stricter,
//! never PASS. The frame keeps its rows and the `Decided` mark.

#![deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_eval::evaluate;
use archkeel_model::{Decision, Model, ModelTree, Reason, UmlTarget, Unsupported};
use serde::Serialize;

#[path = "ruling_rows.rs"]
mod rows;
pub use explain::Explain;
use rows::{explain, InventoryCoverage, PatternCoverage, Rows, RuleWindows};

use crate::{
    build_error::BuildError,
    engine_frame::{EngineFrame, FrameError},
    head::{RuleVerdict, Status},
    report::{Decided, RunStatus},
    run_scope::RunScope,
    status::run_status,
    violation_detail::ViolationDetail,
    why::WhyUnknown,
};

/// The gaps that the core names next to the model. No field holds a verdict: each gap only
/// holds back a PASS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// The reason of each rule that has no decision of the model (an inside rule, a UML target,
    /// each rule of a run without a model).
    pub rules: BTreeMap<String, Reason>,
    /// One reason for the whole contract (a baseline, a missing or refused contract). Then the
    /// frame has no rule row.
    pub contract: Option<String>,
    /// The `GapKind` word of `contract` (AD-546). Empty text is the word `other`.
    pub contract_kind: Option<&'static str>,
    /// A reason that holds back each PASS of the run (the scope of a contract tree).
    pub hold: Option<Reason>,
    /// The UML target row of the tree, by its id (AD-470): the target that the model compares,
    /// or the cause that keeps the row UNKNOWN (AD-494).
    pub uml: Option<(String, UmlTarget)>,
    /// The id of the core's fixed runtime load rule in a linked scan.
    pub fixed_runtime_load: Option<FixedRuntimeLoadRule>,
}

/// The reasons of the rules without a decision: one for each rule, or one for the contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum RuleReasons {
    /// One reason for each rule, by rule id.
    Each(BTreeMap<String, String>),
    /// One reason for all rules.
    All(String),
}

impl RuleReasons {
    /// True when no rule has a reason.
    pub fn is_empty(&self) -> bool {
        match self {
            RuleReasons::Each(each) => each.is_empty(),
            RuleReasons::All(_) => false,
        }
    }
}

/// The decided head of the engine frame. The fields are private: only `rule` makes one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Ruling {
    #[schemars(extend("const" = "archkeel-core-frame-1"))]
    protocol: &'static str,
    #[serde(skip)]
    html: bool,
    #[serde(skip)]
    decided: Decided,
    status: Status,
    /// The kind word and the verdict of each decided rule.
    rules: BTreeMap<String, (String, RuleVerdict)>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    windows: BTreeMap<String, Vec<archkeel_model::Window>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    window_inventory: BTreeMap<String, InventoryCoverage>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rule_windows: BTreeMap<String, RuleWindows>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    window_patterns: BTreeMap<String, BTreeMap<String, PatternCoverage>>,
    #[serde(skip)]
    fixed_runtime_load: Option<RuleVerdict>,
    /// The reason of each UNKNOWN rule.
    explained: BTreeMap<String, String>,
    /// The number of violations of each FAIL rule.
    violations: BTreeMap<String, usize>,
    details: BTreeMap<String, Vec<ViolationDetail>>,
    unknown_kinds: BTreeMap<String, WhyUnknown>,
    /// Each PASS rule of a run with kept pair gaps: the reference engine gives it UNKNOWN, and
    /// the model proves that no kept gap can change it (AD-384 point 4).
    beyond: BTreeMap<String, String>,
    /// The premises of the PASS rules (AD-664, #1549).
    #[serde(flatten)]
    premises: crate::assumed::Premises,
    /// Why the scope of the run is not complete, or `complete`.
    scope: RunScope,
    /// The one assumption that the collector states for its proofs (AD-540). The word of `scope`
    /// stays `complete`: the shell reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    premise: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    excluded_sources: Vec<String>,
    #[serde(skip)]
    unsupported: RuleReasons,
    /// The typed reason of each rule without a decision, UNKNOWN rows and named rows alike. The
    /// baseline key reads these and never the text (AD-546).
    #[serde(skip)]
    causes: BTreeMap<String, Reason>,
    /// The word and the text that name the whole contract, when one reason does.
    #[serde(skip)]
    contract_kind: Option<&'static str>,
    /// What the `explain` part copies; the core adds the coverage gaps of the reply (AD-484).
    #[serde(skip)]
    explain: explain::Collected,
}

impl Ruling {
    /// Request a static presentation of this same ruling, without changing its decision.
    pub fn with_html(mut self, html: bool) -> Self {
        self.html = html;
        self
    }

    /// The `explain` part of the frame (AD-484): the shape of each rule, the path of each cycle
    /// and the gaps that hold each rule. It copies what the decision states and decides nothing.
    pub fn explain(
        &self,
        gaps: &[archkeel_model::CoverageGap],
        unresolved_imports: &[archkeel_model::UnresolvedImport],
    ) -> explain::Explain {
        self.explain.clone().finish(
            gaps,
            unresolved_imports,
            &self.causes,
            &self.windows,
            self.rule_windows
                .iter()
                .map(|(rule, row)| (rule, row.ids.as_slice())),
        )
    }

    /// The decided mark: the status, the run proof of a PASS and the Decision of each rule.
    pub fn decided(&self) -> &Decided {
        &self.decided
    }

    /// The scope of the run: complete, or open with its reason.
    pub fn scope(&self) -> &RunScope {
        &self.scope
    }

    /// The reasons of the rules without a decision.
    pub fn unsupported(&self) -> &RuleReasons {
        &self.unsupported
    }

    /// Each violation as the rule, the source and the target that it names. The baseline reads
    /// these rows (AD-546).
    pub fn violation_rows(&self) -> Vec<(&str, &str, Option<&str>)> {
        self.details
            .iter()
            .flat_map(|(rule, rows)| {
                rows.iter()
                    .map(move |row| (rule.as_str(), row.source(), row.target()))
            })
            .collect()
    }

    /// A baseline cannot accept this rule's FAIL.
    pub fn fixed_runtime_load_failed(&self) -> bool {
        self.fixed_runtime_load == Some(RuleVerdict::Fail)
    }

    /// The typed reason of each rule without a decision (AD-546).
    pub fn causes(&self) -> &BTreeMap<String, Reason> {
        &self.causes
    }

    /// The `GapKind` word of the reason of the whole contract, if one reason names it.
    pub fn contract_kind(&self) -> Option<&'static str> {
        self.contract_kind
    }

    /// The frame of this ruling with the parts of the core: the only maker of `EngineFrame`. It
    /// writes the keys of the ruling and `unsupported.rules`; a part with one of them is refused.
    pub fn frame<P: Serialize>(&self, parts: &P) -> Result<EngineFrame, FrameError> {
        let ruling = serde_json::to_value(self);
        let reasons = serde_json::to_value(&self.unsupported);
        crate::engine_frame::write(ruling, reasons, parts, self.html)
    }
}

/// The ruling of a run: the outcomes of each model of the tree (the root, then each mount,
/// AD-385), the gaps of the core, the status and its proof. A frame that breaks the explaining
/// rows of AD-361 point 5 is an error, never a ruling.
pub fn rule(models: Result<&ModelTree, &Reason>, named: Named) -> Result<Ruling, BuildError> {
    rule_with_edge_links(models, named, false).map(|(ruling, _)| ruling)
}

/// Evaluate once and also give the rules whose FAIL rows cite each import identity; the map is
/// empty unless `keep_links` is set.
pub fn rule_with_edge_links(
    models: Result<&ModelTree, &Reason>,
    named: Named,
    keep_links: bool,
) -> Result<(Ruling, BTreeMap<String, BTreeSet<String>>), BuildError> {
    let observed = models.ok();
    let premise = observed.and_then(|tree| tree.models().find_map(Model::scope_premise));
    let scope = run_scope(models);
    let mut rows = Rows::default();
    let mut edge_links = crate::edge_links::Links::new();
    let mut reasons: BTreeMap<String, String> = BTreeMap::new();
    let mut gaps = named.rules;
    // Each row reads the model whose contract holds its rule; a reason for the whole contract
    // leaves no row.
    let decided = models.ok().filter(|_| named.contract.is_none());
    for model in decided.into_iter().flat_map(ModelTree::models) {
        for (rule, outcome) in model.contract().rules().iter().zip(evaluate(model)) {
            rows.explain.rule(&outcome, model);
            rows.add(&outcome, model, named.hold.as_ref(), &mut gaps)?;
            rows.link_windows(outcome.rule(), model, Model::rule_windows(model, rule));
            collect_secondary(&mut rows, model, rule, outcome.rule());
            if keep_links {
                crate::edge_links::add(&mut edge_links, &outcome);
            }
        }
    }
    let uml = rows.uml(named.uml, decided, models.err(), &mut gaps)?;
    if let Some(rule) = &named.fixed_runtime_load {
        rows.windows_accepted(rule, models, named.contract.as_deref())?;
    }
    let fixed_runtime_load =
        rows.fixed_runtime_load(named.fixed_runtime_load, models, named.contract.as_deref())?;
    for (id, reason) in gaps {
        reasons.insert(id.clone(), reason.to_string());
        rows.causes.insert(id, reason);
    }
    // AD-416: declarations have no decision and cannot make a run PASS by themselves. An UNKNOWN
    // UML row is a row of the run, so the contract has a row that names why it is open.
    let given = named.contract.is_some();
    let contract = named.contract.or_else(|| {
        (models.is_ok()
            && !uml
            && rows
                .decisions
                .iter()
                .all(|(_, decision)| decision.is_none())
            && reasons.is_empty())
        .then(|| Reason::Unsupported(Unsupported::NoRules).to_string())
    });
    let open = contract.is_some()
        || !reasons.is_empty()
        || rows.rules.values().any(|(_, v)| *v == RuleVerdict::Unknown);
    let failed = rows.rules.values().any(|(_, v)| *v == RuleVerdict::Fail);
    let status = run_status(true, failed, scope.is_complete(), open);
    let run = match status {
        Status::Pass => RunStatus::Pass(run_pass(
            &rows.decisions,
            models.map_err(|_| BuildError::PassWithoutProof(None))?,
        )?),
        Status::Fail => RunStatus::Fail,
        Status::Unknown => RunStatus::Unknown,
    };
    let observation = if scope.is_complete() {
        Status::Pass
    } else {
        Status::Unknown
    };
    let contract_kind = match (given, contract.is_some()) {
        (true, _) => Some(named.contract_kind.unwrap_or("other")),
        (false, true) => Some("no_decided_rule"),
        (false, false) => None,
    };
    let unsupported = match contract {
        Some(reason) => RuleReasons::All(reason),
        None => RuleReasons::Each(reasons),
    };
    let fails = rows.explain.declared(&rows.details);
    let premises = crate::assumed::Premises::of(rows.premises, models.ok(), &fails);
    let ruling = Ruling {
        protocol: "archkeel-core-frame-1",
        html: false,
        decided: Decided {
            run,
            observation,
            rules: rows.decisions,
        },
        status,
        rules: rows.rules,
        windows: rows.windows,
        window_inventory: rows.window_inventory,
        rule_windows: rows.rule_windows,
        window_patterns: rows.window_patterns,
        fixed_runtime_load,
        explained: rows.explained,
        violations: rows.violations,
        details: rows.details,
        unknown_kinds: rows.unknown_kinds,
        beyond: rows.beyond,
        premises,
        scope,
        excluded_sources: observed.map_or_else(Vec::new, ModelTree::excluded_sources),
        premise: premise.map(str::to_owned),
        unsupported,
        causes: rows.causes,
        contract_kind,
        explain: rows.explain,
    };
    Ok((ruling, edge_links))
}

fn collect_secondary(rows: &mut Rows, model: &Model, rule: &archkeel_contract::Rule, id: &str) {
    if let Some(primary) = rows.causes.get(id) {
        let reasons = Model::scope(model, |scope| scope.audit_causes(rule));
        rows.explain.secondary(id, primary, reasons);
    }
}

fn run_scope(models: Result<&ModelTree, &Reason>) -> RunScope {
    let open = match models {
        Ok(models) => models
            .models()
            .find_map(|model| model.scope(|scope| scope.run()).err()),
        Err(reason) => Some(reason.clone()),
    };
    open.map_or(RunScope::Complete, RunScope::Open)
}

/// The run proof of the model over the decided rules (L-35b): a PASS needs it.
/// The run proof of the tree (`ModelTree::pass_run`, the one maker of a run PASS of a tree).
fn run_pass(
    decisions: &[(String, Option<Decision>)],
    models: &ModelTree,
) -> Result<archkeel_model::RunPass, BuildError> {
    let decided = decisions
        .iter()
        .filter_map(|(_, decision)| decision.as_ref());
    models
        .pass_run(decided)
        .map_err(|gap| BuildError::PassWithoutProof(Some(gap)))
}

#[cfg(test)]
#[path = "ruling_tests.rs"]
mod tests;
