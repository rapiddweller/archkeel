// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `Ruling`: the decided head of the engine frame of the core (AD-388, #1073 item 4).
//!
//! Eval supplies the status of the run and the verdict of each rule. The frame keeps the
//! rendered rows and the `Decided` mark. The core can supply named gaps.

#![deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_eval::{evaluate, Outcome, RuleResult};
use archkeel_facts::indirect_calls::{IndirectCall, IndirectCalls};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Model, ModelTree, Reason, UmlTarget, Unsupported};
use serde::Serialize;

#[path = "ruling_rows.rs"]
mod rows;
pub use explain::Explain;
use rows::{explain, InventoryCoverage, PatternCoverage, Rows, RuleWindows};

use crate::{
    build_error::BuildError,
    engine_frame::{EngineFrame, FrameError},
    head::{RuleVerdict, Status},
    report::Decided,
    run_scope::{link_door, RunScope, ScopeHolds},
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
    /// Contract findings that do not decide an architecture rule.
    pub notes: BTreeMap<&'static str, String>,
    /// One reason for the whole contract (a baseline, a missing or refused contract). Then the
    /// frame has no rule row.
    pub contract: Option<String>,
    /// The `GapKind` word of `contract` (AD-546). Empty text is the word `other`.
    pub contract_kind: Option<archkeel_facts::reason::GapKind>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    rust_indirect_calls: Option<IndirectReport>,
    /// Items that only another platform builds: listed, holding no rule (AD-2406).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    platform_coverage: Vec<archkeel_facts::door::PlatformGap>,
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
    /// The complete scope reasons, with the exact gap ID when one exists.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    scope_holds: BTreeMap<String, ScopeHolds>,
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
    contract_kind: Option<archkeel_facts::reason::GapKind>,
    /// What the `explain` part copies; the core adds the coverage gaps of the reply (AD-484).
    #[serde(skip)]
    explain: explain::Collected,
}

/// The compiler inventory shown in a scan frame or a system part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct IndirectReport {
    complete: bool,
    milliseconds: Option<u64>,
    external_sites: u64,
    windows: Vec<IndirectWindow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct IndirectWindow {
    #[serde(flatten)]
    call: IndirectCall,
    anchor: String,
    approval: Option<archkeel_model::WindowDecision>,
}

impl IndirectReport {
    fn of(inventory: &IndirectCalls) -> Self {
        Self {
            complete: inventory.complete,
            milliseconds: inventory.milliseconds,
            external_sites: inventory.external_sites,
            windows: inventory
                .sites
                .iter()
                .map(|call| IndirectWindow {
                    anchor: archkeel_model::indirect_anchor(&call.site).unwrap_or_default(),
                    call: call.clone(),
                    approval: None,
                })
                .collect(),
        }
    }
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
    pub fn contract_kind(&self) -> Option<archkeel_facts::reason::GapKind> {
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
    let (scope, scope_reasons, holds_complete) = archkeel_eval::run_scope(models);
    let mut rows = Rows::default();
    let mut gaps = named.rules;
    let mut doors = BTreeMap::new();
    let inventory = named
        .fixed_runtime_load
        .as_ref()
        .map(FixedRuntimeLoadRule::windows_id);
    // Each row reads the model whose contract holds its rule; a reason for the whole contract
    // leaves no row.
    let decided = models.ok().filter(|_| named.contract.is_none());
    let evaluated: Vec<_> = decided
        .into_iter()
        .flat_map(ModelTree::models)
        .map(|model| (model, evaluate(model, named.hold.as_ref())))
        .collect();
    let edge_links = collect_rules(&mut rows, &evaluated, &mut gaps, &mut doors, keep_links)?;
    let uml_result = decided
        .zip(named.uml.as_ref())
        .map(|(tree, (_, target))| archkeel_eval::decide_uml(tree, target));
    let uml = rows.uml(named.uml, uml_result.as_ref(), models.err(), &mut gaps)?;
    let builtins = collect_builtins(
        &mut rows,
        named.fixed_runtime_load.as_ref(),
        models,
        named.contract.as_deref(),
    )?;
    let fixed_runtime_load = builtins.as_ref().map(|(load, _)| *load);
    let reasons = record_gaps(&mut rows, gaps);
    let given = named.contract.is_some();
    let contract = contract_reason(named.contract, models.is_ok(), uml, &rows, &reasons);
    let supplemental = uml_result
        .iter()
        .map(|uml| &uml.result)
        .chain(builtins.iter().flat_map(|(_, results)| results));
    let run = archkeel_eval::decide_run(
        evaluated.iter().flat_map(|(_, outcomes)| outcomes),
        supplemental,
        models.ok(),
        &scope,
        contract.is_some() || !reasons.is_empty(),
    )
    .map_err(BuildError::PassWithoutProof)?;
    let decided = Decided {
        run,
        rules: std::mem::take(&mut rows.decisions),
    };
    let contract_kind = if given {
        Some(named.contract_kind.unwrap_or(GapKind::Other))
    } else {
        contract.as_ref().map(|_| GapKind::NoDecidedRule)
    };
    let unsupported = match contract {
        Some(reason) => RuleReasons::All(reason),
        None => RuleReasons::Each(reasons),
    };
    let fails = rows.explain.declared(&rows.details);
    let scope_holds = scope_holds(
        inventory,
        (scope_reasons, holds_complete),
        observed,
        &rows,
        &doors,
    );
    let premises = crate::assumed::Premises::of(rows.premises, models.ok(), &fails, named.notes);
    let ruling = Ruling {
        protocol: "archkeel-core-frame-1",
        html: false,
        status: decided.status(),
        decided,
        rules: rows.rules,
        windows: rows.windows,
        window_inventory: rows.window_inventory,
        rule_windows: rows.rule_windows,
        window_patterns: rows.window_patterns,
        rust_indirect_calls: observed
            .and_then(|tree| tree.root().rust_indirect_calls())
            .map(IndirectReport::of),
        platform_coverage: observed
            .map(|tree| tree.root().platform_coverage().to_vec())
            .unwrap_or_default(),
        fixed_runtime_load,
        explained: rows.explained,
        violations: rows.violations,
        details: rows.details,
        unknown_kinds: rows.unknown_kinds,
        beyond: rows.beyond,
        premises,
        scope_holds,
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

fn collect_builtins(
    rows: &mut Rows,
    rule: Option<&FixedRuntimeLoadRule>,
    models: Result<&ModelTree, &Reason>,
    hold: Option<&str>,
) -> Result<Option<(RuleVerdict, [RuleResult; 2])>, BuildError> {
    let Some(rule) = rule else {
        return Ok(None);
    };
    let mut inventory = archkeel_eval::windows_accepted(models, rule, hold);
    let load = archkeel_eval::fixed_runtime_load(models, rule, hold);
    rows.windows_accepted(rule, models, &mut inventory)?;
    let encoded = rows.fixed_runtime_load(rule, &load)?;
    Ok(Some((encoded, [inventory.result, load.result])))
}

fn record_gaps(rows: &mut Rows, gaps: BTreeMap<String, Reason>) -> BTreeMap<String, String> {
    let mut reasons = BTreeMap::new();
    for (id, reason) in gaps {
        reasons.insert(id.clone(), reason.to_string());
        rows.causes.insert(id, reason);
    }
    reasons
}

fn contract_reason(
    reason: Option<String>,
    observed: bool,
    uml: bool,
    rows: &Rows,
    reasons: &BTreeMap<String, String>,
) -> Option<String> {
    reason.or_else(|| {
        (observed && !uml && rows.decisions.is_empty() && reasons.is_empty())
            .then(|| Reason::Unsupported(Unsupported::NoRules).to_string())
    })
}

fn scope_holds(
    inventory: Option<String>,
    (reasons, complete): (Vec<Reason>, bool),
    models: Option<&ModelTree>,
    rows: &Rows,
    doors: &BTreeMap<String, String>,
) -> BTreeMap<String, ScopeHolds> {
    let Some(id) = inventory else {
        return BTreeMap::new();
    };
    let gaps = models.into_iter().flat_map(|tree| {
        tree.root()
            .graph()
            .coverage_gaps()
            .iter()
            .chain(tree.models().flat_map(|model| model.page_load_gaps()))
    });
    BTreeMap::from([(
        id,
        ScopeHolds::of(&reasons, gaps, &rows.windows, doors, complete),
    )])
}

fn collect_rules(
    rows: &mut Rows,
    evaluated: &[(&Model, Vec<Outcome>)],
    gaps: &mut BTreeMap<String, Reason>,
    doors: &mut BTreeMap<String, String>,
    keep_links: bool,
) -> Result<crate::edge_links::Links, BuildError> {
    let mut edge_links = crate::edge_links::Links::new();
    for (model, outcomes) in evaluated {
        for (rule, outcome) in model.contract().rules().iter().zip(outcomes) {
            rows.explain.rule(outcome, model);
            rows.add(outcome, model, gaps)?;
            collect_secondary(rows, model, rule, outcome.rule(), doors);
            if let Some(held) = model.written_site_holds(rule) {
                rows.explain.written(outcome.rule(), held);
            }
            if keep_links {
                crate::edge_links::add(&mut edge_links, outcome);
            }
        }
    }
    Ok(edge_links)
}

fn collect_secondary(
    rows: &mut Rows,
    model: &Model,
    rule: &archkeel_contract::Rule,
    id: &str,
    doors: &mut BTreeMap<String, String>,
) {
    if let Some(primary) = rows.causes.get(id) {
        link_door(doors, id, primary);
        let reasons = model.audit_rule_causes(rule);
        if reasons.first() == Some(primary) {
            for reason in reasons.iter().skip(1) {
                link_door(doors, id, reason);
            }
        }
        rows.explain.secondary(id, primary, reasons);
    }
}

#[cfg(test)]
#[path = "ruling_tests.rs"]
mod tests;
