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
use archkeel_eval::{Evaluated, Outcome};
use archkeel_facts::indirect_calls::{CompilerProvenance, IndirectCall, IndirectCalls};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Model, ModelTree, Reason, UmlTarget};
use serde::Serialize;

#[path = "ruling_rows.rs"]
mod rows;
pub use explain::Explain;
use rows::{explain, Rows};

use crate::{
    build_error::BuildError,
    engine_frame::{EngineFrame, FrameError},
    head::{RuleVerdict, Status},
    report::Decided,
    rule_publication::PublishedWindow,
    run_scope::{link_door, RunScope, ScopeHolds},
};

pub use crate::rule_publication::RulePublication;

/// The gaps that the core names next to the model. No field holds a verdict: each gap only
/// holds back a PASS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// The reason of each rule that has no decision of the model (an inside rule, a UML target,
    /// each rule of a run without a model).
    pub rules: BTreeMap<String, Reason>,
    /// Contract findings that do not decide an architecture rule.
    pub notes: BTreeMap<&'static str, String>,
    /// One reason for the whole contract, such as a missing or refused contract.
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
    #[schemars(extend("const" = "archkeel-core-frame-2"))]
    protocol: &'static str,
    #[serde(skip)]
    html: bool,
    #[serde(skip)]
    decided: Decided,
    status: Status,
    #[serde(flatten)]
    publication: RulePublication,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust_indirect_calls: Option<IndirectReport>,
    /// Items that only another platform builds: listed, holding no rule (AD-2406).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    platform_coverage: Vec<archkeel_facts::door::PlatformGap>,
    #[serde(skip)]
    fixed_runtime_load: Option<RuleVerdict>,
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
    contract_kind: Option<archkeel_facts::reason::GapKind>,
    /// What the `explain` part copies; the core adds the coverage gaps of the reply (AD-484).
    #[serde(skip)]
    explain: explain::Collected,
}

/// The compiler inventory shown in a scan frame or a system part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct IndirectReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    provenance: Option<CompilerProvenance>,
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
    approval: Option<archkeel_eval::WindowDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window_id: Option<String>,
}

impl IndirectReport {
    fn of(inventory: &IndirectCalls, windows: &BTreeMap<String, Vec<PublishedWindow>>) -> Self {
        let by_site: BTreeMap<_, _> = windows
            .values()
            .flatten()
            .filter_map(|window| match &window.observed.origin {
                archkeel_model::WindowOrigin::IndirectCall { site } => Some((site, window)),
                archkeel_model::WindowOrigin::Gap { .. }
                | archkeel_model::WindowOrigin::DynamicImport { .. }
                | archkeel_model::WindowOrigin::PageWrite { .. } => None,
            })
            .collect();
        Self {
            provenance: inventory.provenance.clone(),
            complete: inventory.complete,
            milliseconds: inventory.milliseconds,
            external_sites: inventory.external_sites,
            windows: inventory
                .sites
                .iter()
                .map(|call| IndirectWindow {
                    anchor: archkeel_model::indirect_anchor(&call.site).unwrap_or_default(),
                    call: call.clone(),
                    approval: by_site
                        .get(&call.site)
                        .and_then(|window| window.approval.clone()),
                    window_id: by_site
                        .get(&call.site)
                        .map(|window| window.observed.id.clone()),
                })
                .collect(),
        }
    }
}

impl Ruling {
    /// The verdict published in the frame.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Hand the typed ruling and its evidence to the system publisher.
    pub fn into_system_part(self) -> PartRuling {
        PartRuling {
            rules: self.publication,
            unsupported: self.unsupported,
            premise: self.premise,
            excluded_sources: self.excluded_sources,
            rust_indirect_calls: self.rust_indirect_calls,
            platform_coverage: self.platform_coverage,
        }
    }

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
            &self.publication.windows,
            self.publication
                .rule_windows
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
        self.publication
            .details
            .iter()
            .flat_map(|(rule, rows)| {
                rows.iter()
                    .map(move |row| (rule.as_str(), row.source(), row.target()))
            })
            .collect()
    }

    /// The original facts cited by violation rows and their paths.
    pub fn cited_facts(&self) -> impl Iterator<Item = &str> {
        self.publication
            .details
            .values()
            .flatten()
            .flat_map(|detail| detail.cited_facts())
    }

    /// A baseline cannot accept this rule's FAIL.
    pub fn fixed_runtime_load_failed(&self) -> bool {
        self.fixed_runtime_load == Some(RuleVerdict::Fail)
    }

    /// The typed reason of each rule without a decision (AD-546).
    pub fn causes(&self) -> &BTreeMap<String, Reason> {
        &self.causes
    }

    /// Additional eval holds for a rule with a primary reason.
    pub fn secondary_holds(&self, rule: &str) -> &[Reason] {
        self.explain.secondary_holds(rule)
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

/// Ruling data used by the system publisher in addition to the typed eval result.
pub struct PartRuling {
    /// Rule verdicts and evidence.
    pub rules: RulePublication,
    /// Reasons for rules the run could not evaluate.
    pub unsupported: RuleReasons,
    /// The collector's stated premise.
    pub premise: Option<String>,
    /// Source paths excluded by the collector.
    pub excluded_sources: Vec<String>,
    /// The bound compiler inventory, if present.
    pub rust_indirect_calls: Option<IndirectReport>,
    /// Observations limited to a different build platform.
    pub platform_coverage: Vec<archkeel_facts::door::PlatformGap>,
}

/// Encode the verdicts and gaps. Include the rules whose FAIL rows cite each import identity
/// when `keep_links` is set.
pub fn render_ruling(
    observed: Option<&ModelTree>,
    named: Named,
    evaluated: Evaluated<'_>,
    keep_links: bool,
) -> Result<(Ruling, BTreeMap<String, BTreeSet<String>>), BuildError> {
    let (evaluated, run) = evaluated.into_parts();
    let premise = observed.and_then(|tree| tree.models().find_map(Model::scope_premise));
    let mut rows = Rows::default();
    let mut gaps = named.rules;
    let mut doors = BTreeMap::new();
    let inventory = named
        .fixed_runtime_load
        .as_ref()
        .map(FixedRuntimeLoadRule::windows_id);
    let edge_links = collect_rules(
        &mut rows,
        &evaluated.rules,
        &mut gaps,
        &mut doors,
        keep_links,
    )?;
    if let Some((id, uml)) = evaluated.uml {
        rows.uml(id, uml, &mut gaps)?;
    }
    let mut fixed_runtime_load = None;
    if let Some((rule, (inventory, load))) = named.fixed_runtime_load.zip(evaluated.builtins) {
        let model = observed.map(ModelTree::root).and_then(|model| {
            evaluated
                .approvals
                .get(&model.serial())
                .map(|approvals| (model, approvals))
        });
        rows.windows_accepted(&rule, model, inventory)?;
        fixed_runtime_load = Some(rows.fixed_runtime_load(&rule, &load)?);
    }
    let reasons = record_gaps(&mut rows, gaps);
    let scope = run.scope().clone();
    let scope_holds = scope_holds(inventory, run.scope_holds(), observed, &rows, &doors);
    let decided = Decided {
        run,
        rules: std::mem::take(&mut rows.decisions),
    };
    let contract_kind = named
        .contract
        .as_ref()
        .map(|_| named.contract_kind.unwrap_or(GapKind::Other));
    let unsupported = match named.contract {
        Some(reason) => RuleReasons::All(reason),
        None => RuleReasons::Each(reasons),
    };
    let premises = crate::assumed::Premises::of(
        rows.premises,
        observed,
        rows.fail_from_declared_reach,
        named.notes,
    );
    let rust_indirect_calls = observed
        .and_then(|tree| tree.root().rust_indirect_calls())
        .map(|inventory| IndirectReport::of(inventory, &rows.windows));
    let ruling = Ruling {
        protocol: "archkeel-core-frame-2",
        html: false,
        status: decided.status(),
        decided,
        publication: RulePublication {
            rules: rows.rules,
            windows: rows.windows,
            window_inventory: rows.window_inventory,
            rule_windows: rows.rule_windows,
            rule_holds: rows.rule_holds,
            window_patterns: rows.window_patterns,
            explained: rows.explained,
            violations: rows.violations,
            details: rows.details,
            unknown_kinds: rows.unknown_kinds,
            beyond: BTreeMap::new(),
            premises,
            scope_holds,
        },
        rust_indirect_calls,
        platform_coverage: observed
            .map(|tree| tree.root().platform_coverage().to_vec())
            .unwrap_or_default(),
        fixed_runtime_load,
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

fn record_gaps(rows: &mut Rows, gaps: BTreeMap<String, Reason>) -> BTreeMap<String, String> {
    let mut reasons = BTreeMap::new();
    for (id, reason) in gaps {
        reasons.insert(id.clone(), reason.to_string());
        rows.causes.insert(id, reason);
    }
    reasons
}

fn scope_holds(
    inventory: Option<String>,
    (reasons, complete): (&[Reason], bool),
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
        ScopeHolds::of(
            reasons,
            gaps,
            rows.windows.iter().flat_map(|(rule, windows)| {
                windows
                    .iter()
                    .map(move |window| (&window.observed.id, rule))
            }),
            doors,
            complete,
        ),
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
        for outcome in outcomes {
            rows.explain.rule(outcome, model);
            rows.add(outcome, model, gaps)?;
            collect_holds(rows, outcome, doors);
            if keep_links {
                crate::edge_links::add(&mut edge_links, outcome);
            }
        }
    }
    Ok(edge_links)
}

fn collect_holds(rows: &mut Rows, outcome: &Outcome, doors: &mut BTreeMap<String, String>) {
    let id = outcome.rule();
    let holds = outcome.result().holds();
    if let Some(primary) = rows.causes.get(id) {
        link_door(doors, id, primary);
        rows.explain.secondary(id, Some(primary), holds);
    } else if outcome.result().conformity() == archkeel_eval::Conformity::Fail {
        rows.explain.secondary(id, None, holds);
    }
    for reason in holds {
        link_door(doors, id, reason);
    }
    if let Some(held) = holds
        .iter()
        .find(|hold| matches!(hold, Reason::NotComplete(Cause::WrittenSites(_))))
    {
        rows.explain.written(id, held.clone());
    }
}

#[cfg(test)]
#[path = "ruling_tests.rs"]
mod tests;
