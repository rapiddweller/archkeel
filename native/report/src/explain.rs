// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `explain` part gives the shape of each rule, each cycle path and the gap links (AD-484).
//! It copies the reason of each rule without changing the verdict or computing a new hold.
//!
//! Each list has a budget. A list over its budget keeps the first rows, sets `truncated` and keeps
//! the exact `total`: a short list never hides its size.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{head_of, Rule};
use archkeel_eval::{CycleStep, Outcome, Violation};
use archkeel_model::{
    shape, Applied, Cause, CoverageGap, Incomplete, Model, PairOrigin, Reason, Shape, UmlGap,
};
use serde::Serialize;

#[path = "explain_interface.rs"]
mod interface;
#[path = "explain_limits.rs"]
mod limits;
use interface::{distinct, interface_value, origin_counts, uml_value};
use limits::{
    budgets_schema, version_schema, Budgets, BUDGETS, MAX_CYCLES, MAX_EVIDENCE, MAX_GAPS, MAX_HELD,
    MAX_RULES, MAX_STEPS, VERSION,
};

use crate::why::WhyUnknown;

/// The shape of one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(crate) struct RuleShape {
    kind: &'static str,
    direction: &'static str,
    source: Vec<String>,
    target: Vec<String>,
}

/// One step of a cycle path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct Step {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    possible: bool,
    from: String,
    to: String,
    from_component: Option<String>,
    to_component: Option<String>,
    imports: usize,
    /// The declared edges of the step: the declaration, the module of its site and the module that
    /// it may load (AD-1057).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    declared: Vec<DeclaredEdge>,
    evidence: Vec<String>,
    evidence_total: usize,
}

/// One possible import that a declaration supplies to a cycle step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct DeclaredEdge {
    declaration: String,
    source: String,
    target: String,
}

/// One cycle: its members and one closed path through them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct CyclePath {
    id: String,
    /// The position of the violation in `details` of the rule.
    index: usize,
    members: Vec<String>,
    path: Vec<Step>,
    steps_total: usize,
    truncated: bool,
}

/// The cycles of one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct Cycles {
    total: usize,
    truncated: bool,
    items: Vec<CyclePath>,
}

/// What kind of gap holds a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum HoldKind {
    CoverageGaps,
    PairGaps,
    AllowedPairGaps,
    /// Gaps that state their effect, and the rule reads the effect (AD-564).
    ScopedGaps,
    UnknownImports,
    /// The imports of an `interface_boundary` rule that it could not decide (`interface`).
    InterfaceImports,
    /// The assessments of a UML target that the core cannot decide (`uml`).
    UmlAssessments,
    NoSourceFiles,
    /// Any other cause: the text of `explained` names it.
    Other,
}

/// What the reason of one rule says about the gaps that hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Held {
    cause: WhyUnknown,
    kind: HoldKind,
    pairs: Vec<(String, String, Option<PairOrigin>)>,
    /// The ids of the gaps that the reason itself names (AD-564).
    ids: Vec<String>,
    unnamed_imports: usize,
    /// The held imports of an interface rule, as the frame writes them.
    interface: Option<serde_json::Value>,
    /// The undecided assessments of a UML target, as the frame writes them.
    uml: Option<serde_json::Value>,
    imports_total: usize,
}

impl Held {
    /// The kind of hold that a reason states, with the pairs, the gap ids and the unnamed
    /// imports that it names.
    fn of(reason: &Reason) -> Held {
        let mut held = Held {
            cause: WhyUnknown::of(reason),
            kind: HoldKind::Other,
            pairs: Vec::new(),
            ids: Vec::new(),
            unnamed_imports: 0,
            interface: None,
            uml: None,
            imports_total: 0,
        };
        if let Reason::Uml(UmlGap::Undecided {
            count,
            kinds,
            absent,
        }) = reason
        {
            held.kind = HoldKind::UmlAssessments;
            held.uml = Some(uml_value(*count, kinds, absent));
            held.imports_total = *count;
        }
        if let Reason::Interface(hold) = reason {
            held.kind = HoldKind::InterfaceImports;
            held.interface = Some(interface_value(hold));
            held.imports_total = hold.total();
        }
        if let Reason::Incomplete(incomplete) = reason {
            held.kind = match incomplete {
                Incomplete::CoverageGaps { .. } => HoldKind::CoverageGaps,
                Incomplete::UnknownImports(count) => {
                    held.unnamed_imports = *count;
                    HoldKind::UnknownImports
                }
                Incomplete::NoSourceFiles => HoldKind::NoSourceFiles,
            };
        }
        if let Reason::NotComplete(Cause::PairGaps(pairs)) = reason {
            held.kind = HoldKind::PairGaps;
            held.pairs = distinct(pairs.pairs(), pairs.origins());
        }
        if let Reason::NotComplete(Cause::AllowedPairGaps(pairs)) = reason {
            held.kind = HoldKind::AllowedPairGaps;
            held.pairs = distinct(pairs.pairs(), &[]);
        }
        if let Reason::NotComplete(Cause::ScopedGaps(scoped)) = reason {
            held.kind = HoldKind::ScopedGaps;
            held.ids = scoped.ids().to_vec();
        }
        held
    }
}

/// The facts that `explain` collects while the rules are decided.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Collected {
    rules: BTreeMap<String, RuleShape>,
    cycles: BTreeMap<String, Cycles>,
    held: BTreeMap<String, Held>,
    secondary: BTreeMap<String, Vec<Reason>>,
}

impl Collected {
    pub(crate) fn built_in(&mut self, id: &str, kind: &'static str) {
        self.rules.insert(
            id.to_owned(),
            RuleShape {
                kind,
                direction: "none",
                source: Vec::new(),
                target: Vec::new(),
            },
        );
    }

    /// The declared (importer, imported) pairs of each row of each rule, and for each rule with a
    /// cycle the ids of the declarations that supply a step of a cycle. The join of a cycle is by
    /// the id of the declared import (AD-1057), not by module names.
    pub(crate) fn declared(
        &self,
        details: &BTreeMap<String, Vec<crate::violation_detail::ViolationDetail>>,
    ) -> (crate::assumed::DeclaredPairs, BTreeMap<String, Vec<String>>) {
        let pairs = crate::violation_detail::ViolationDetail::declared_by_rule(details);
        let mut found = BTreeMap::new();
        for (rule, cycles) in &self.cycles {
            let steps = cycles.items.iter().flat_map(|item| &item.path);
            let ids: BTreeSet<String> = steps
                .flat_map(|step| step.declared.iter().map(|edge| edge.declaration.clone()))
                .collect();
            found.insert(rule.clone(), ids.into_iter().collect());
        }
        (pairs, found)
    }
}

impl Collected {
    /// The shape of the rule of an outcome, and the cycles of its violations.
    pub(crate) fn rule(&mut self, outcome: &Outcome, model: &Model) {
        let id = outcome.rule();
        let found = model
            .contract()
            .rules()
            .iter()
            .find(|rule: &&Rule| head_of(rule).id().as_text() == id);
        if let Some(rule) = found {
            let Shape {
                kind,
                direction,
                source,
                target,
            } = shape(model.contract(), rule);
            self.rules.insert(
                id.to_owned(),
                RuleShape {
                    kind: crate::kind::word(kind),
                    direction: direction.word(),
                    source,
                    target,
                },
            );
        }
        let cycles: Vec<CyclePath> = outcome
            .violations()
            .iter()
            .enumerate()
            .filter_map(|(index, violation)| {
                if let Violation::Cycle(cycle) = violation {
                    Some(cycle_path(index, cycle, model))
                } else {
                    None
                }
            })
            .collect();
        if !cycles.is_empty() {
            let total = cycles.len();
            self.cycles.insert(
                id.to_owned(),
                Cycles {
                    total,
                    truncated: total > MAX_CYCLES,
                    items: cycles.into_iter().take(MAX_CYCLES).collect(),
                },
            );
        }
    }

    /// The reason of a rule that has no verdict.
    pub(crate) fn unknown(&mut self, rule: &str, reason: &Reason) {
        self.held.insert(rule.to_owned(), Held::of(reason));
    }

    pub(crate) fn secondary(&mut self, rule: &str, primary: &Reason, reasons: Vec<Reason>) {
        if let [first, _, ..] = reasons.as_slice() {
            if first == primary {
                self.secondary.insert(rule.to_owned(), reasons);
            }
        }
    }
}

fn cycle_path(index: usize, cycle: &archkeel_eval::Cyclic, model: &Model) -> CyclePath {
    let steps_total = cycle.path.len();
    let applied = model.graph().trojan_horses().applied();
    CyclePath {
        id: cycle.id.clone(),
        index,
        members: cycle.members.clone(),
        path: (cycle.path.iter().take(MAX_STEPS))
            .map(|each| step(each, applied))
            .collect(),
        steps_total,
        truncated: steps_total > MAX_STEPS,
    }
}

/// The declared edges behind the imports of a step: a declared import has the id that its
/// declaration gives it, so the join needs no module name.
fn declared_edges(step: &CycleStep, applied: &[Applied]) -> Vec<DeclaredEdge> {
    let edges = applied
        .iter()
        .flat_map(|site| site.edges.iter().map(move |edge| (site, edge)));
    let used = edges.filter(|(_, (_, id))| step.imports.contains(id));
    let edge = |(site, (target, _)): (&Applied, &(String, String))| DeclaredEdge {
        declaration: site.id.clone(),
        source: site.module.clone(),
        target: target.clone(),
    };
    used.map(edge).collect()
}

fn step(step: &CycleStep, applied: &[Applied]) -> Step {
    Step {
        declared: declared_edges(step, applied),
        possible: step.possible,
        from: step.from.clone(),
        to: step.to.clone(),
        from_component: step.from_component.clone(),
        to_component: step.to_component.clone(),
        imports: step.imports.len(),
        evidence: step.evidence.iter().take(MAX_EVIDENCE).cloned().collect(),
        evidence_total: step.evidence.len(),
    }
}

/// The pair of a gap between two modules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct Pair {
    source: String,
    target: String,
    /// Why the pair holds an interface rule; absent for the other rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust_dispatch: Option<archkeel_facts::data::DispatchHold>,
}

/// The gaps that hold one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct RuleHolds {
    cause: WhyUnknown,
    kind: HoldKind,
    /// The ids of the coverage gaps of the reply that hold the rule.
    gaps: Vec<String>,
    /// The first module pairs that hold the rule (a pair is two modules with a gap between them).
    pairs: Vec<Pair>,
    /// Held pairs or scoped gaps with compiler evidence, including those outside the sample.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rust_dispatch_counts: BTreeMap<archkeel_facts::data::DispatchCause, usize>,
    /// The number of module pairs that hold the rule. A pair can have several gap records. A
    /// rule that no pair holds counts gap ids. `pairs` and `gaps` keep at most `held_per_rule`.
    total: usize,
    /// True when `total` is larger than the lists that this frame keeps.
    truncated: bool,
    /// The imports that the collector could not resolve and that no gap names.
    unnamed_imports: usize,
    /// The number of held pairs of each origin, for an interface rule.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    origins: Vec<serde_json::Value>,
    /// The held imports of an interface rule, each with its stated cause.
    #[serde(skip_serializing_if = "Option::is_none")]
    interface: Option<serde_json::Value>,
    /// The undecided assessments of a UML target rule, with the absent symbols and their causes.
    #[serde(skip_serializing_if = "Option::is_none")]
    uml: Option<serde_json::Value>,
}

/// One coverage gap and the rules that it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct GapHolds {
    id: String,
    kind: String,
    reason: String,
    rules: Vec<String>,
    rules_total: usize,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust_dispatch: Option<Box<archkeel_facts::data::DispatchHold>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct Holds {
    rules: BTreeMap<String, RuleHolds>,
    gaps: Vec<GapHolds>,
    /// The number of coverage gaps of the reply.
    gaps_total: usize,
    /// The number of coverage gaps that hold at least one rule.
    gaps_holding: usize,
    gaps_truncated: bool,
}

/// The `explain` part of the frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Explain {
    #[schemars(schema_with = "version_schema")]
    version: u8,
    #[schemars(schema_with = "budgets_schema")]
    budgets: Budgets,
    rules: BTreeMap<String, RuleShape>,
    cycles: BTreeMap<String, Cycles>,
    holds: Holds,
    #[serde(skip_serializing_if = "Option::is_none")]
    audit: Option<Audit>,
}

/// The gaps of a rule that its reason names: the ids of the gaps of the reply that it holds.
fn ids_of(held: &Held, gaps: &[CoverageGap]) -> Vec<String> {
    match held.kind {
        HoldKind::CoverageGaps => gaps
            .iter()
            .filter(|gap| gap.whole)
            .map(|gap| gap.id.clone())
            .collect(),
        HoldKind::PairGaps | HoldKind::AllowedPairGaps => {
            let pairs: BTreeSet<(&str, &str)> = held
                .pairs
                .iter()
                .map(|(source, target, _)| (source.as_str(), target.as_str()))
                .collect();
            gaps.iter()
                .filter(|gap| match (&gap.source, &gap.module) {
                    (Some(source), Some(module)) => pairs.contains(&(source.as_str(), module)),
                    _ => false,
                })
                .map(|gap| gap.id.clone())
                .collect()
        }
        HoldKind::ScopedGaps => held.ids.clone(),
        HoldKind::UnknownImports
        | HoldKind::InterfaceImports
        | HoldKind::UmlAssessments
        | HoldKind::NoSourceFiles
        | HoldKind::Other => Vec::new(),
    }
}

impl Collected {
    /// The part of the frame, with the coverage gaps of the reply that the pairs and the run
    /// scope refer to.
    pub(crate) fn finish<'a>(
        self,
        gaps: &[CoverageGap],
        unresolved_imports: &[archkeel_model::UnresolvedImport],
        causes: &BTreeMap<String, Reason>,
        windows: &BTreeMap<String, Vec<archkeel_model::Window>>,
        links: impl Iterator<Item = (&'a String, &'a [String])>,
    ) -> Explain {
        let audit = audit(
            gaps,
            unresolved_imports,
            causes,
            &self.secondary,
            windows,
            links,
        );
        let compiler: BTreeMap<_, _> = gaps
            .iter()
            .filter_map(|gap| gap.rust_dispatch.as_deref())
            .map(|hold| ((hold.source.as_str(), hold.target.as_str()), hold))
            .collect();
        let compiler_by_id: BTreeMap<_, _> = gaps
            .iter()
            .filter_map(|gap| Some((gap.id.as_str(), gap.rust_dispatch.as_deref()?)))
            .collect();
        let mut held_by_rule: BTreeMap<String, RuleHolds> = BTreeMap::new();
        let mut rules_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (rule, held) in &self.held {
            let ids = ids_of(held, gaps);
            for id in &ids {
                rules_of.entry(id.clone()).or_default().push(rule.clone());
            }
            // A pair rule counts distinct pairs; a record count would not match the noun.
            let total = match held.kind {
                HoldKind::PairGaps | HoldKind::AllowedPairGaps => held.pairs.len(),
                HoldKind::InterfaceImports | HoldKind::UmlAssessments => held.imports_total,
                HoldKind::CoverageGaps
                | HoldKind::ScopedGaps
                | HoldKind::UnknownImports
                | HoldKind::NoSourceFiles
                | HoldKind::Other => ids.len(),
            };
            let mut rust_dispatch_counts = BTreeMap::new();
            let dispatches = held.pairs.iter().filter_map(|(source, target, _)| {
                compiler.get(&(source.as_str(), target.as_str()))
            });
            let scoped = ids
                .iter()
                .filter(|_| held.kind == HoldKind::ScopedGaps)
                .filter_map(|id| compiler_by_id.get(id.as_str()));
            for hold in dispatches.chain(scoped) {
                *rust_dispatch_counts.entry(hold.cause).or_insert(0) += 1;
            }
            held_by_rule.insert(
                rule.clone(),
                RuleHolds {
                    cause: held.cause,
                    kind: held.kind,
                    // The host checks that no list is longer than `total`, which counts pairs here.
                    gaps: ids.into_iter().take(MAX_HELD.min(total)).collect(),
                    pairs: held
                        .pairs
                        .iter()
                        .take(MAX_HELD)
                        .map(|(source, target, origin)| Pair {
                            source: source.clone(),
                            target: target.clone(),
                            origin: origin.map(PairOrigin::word),
                            rust_dispatch: compiler
                                .get(&(source.as_str(), target.as_str()))
                                .map(|hold| (*hold).clone()),
                        })
                        .collect(),
                    rust_dispatch_counts,
                    total,
                    truncated: total > MAX_HELD,
                    unnamed_imports: held.unnamed_imports,
                    origins: origin_counts(&held.pairs),
                    interface: held.interface.clone(),
                    uml: held.uml.clone(),
                },
            );
        }
        let listed = gap_holds(gaps, &rules_of);
        let holding = listed.len();
        Explain {
            version: VERSION,
            budgets: BUDGETS,
            rules: self.rules,
            cycles: self.cycles,
            holds: Holds {
                rules: held_by_rule,
                gaps: listed.into_iter().take(MAX_GAPS).collect(),
                gaps_total: gaps.len(),
                gaps_holding: holding,
                gaps_truncated: holding > MAX_GAPS,
            },
            audit,
        }
    }
}

fn gap_holds(gaps: &[CoverageGap], rules_of: &BTreeMap<String, Vec<String>>) -> Vec<GapHolds> {
    gaps.iter()
        .filter_map(|gap| {
            let rules = rules_of.get(&gap.id)?;
            Some(GapHolds {
                id: gap.id.clone(),
                kind: gap.kind.clone(),
                reason: gap.title.clone(),
                rules_total: rules.len(),
                truncated: rules.len() > MAX_RULES,
                rules: rules.iter().take(MAX_RULES).cloned().collect(),
                rust_dispatch: gap.rust_dispatch.clone(),
            })
        })
        .collect()
}

const AUDIT_PAGE_SIZE: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct Audit {
    total: usize,
    pages: Vec<Vec<AuditRow>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct AuditRow {
    rule: String,
    blocker: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    evidence: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    site: Option<AuditSite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    route: Option<AuditRoute>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uml: Option<AuditUml>,
    first_action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct AuditSite {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct AuditRoute {
    source: String,
    target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    withheld_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum AuditUml {
    AbsentSymbol {
        symbol: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        module: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<archkeel_facts::vocab::RouteWithheld>,
        #[serde(skip_serializing_if = "Option::is_none")]
        at: Option<String>,
    },
    UndecidedAssessments {
        count: usize,
        kinds: Vec<String>,
    },
}

fn gap_route(gap: &CoverageGap) -> Option<AuditRoute> {
    Some(AuditRoute {
        source: gap.source.clone()?,
        target: gap.module.clone()?,
        name: None,
        withheld_at: None,
    })
}

fn referring_site(gap: &CoverageGap) -> Option<AuditSite> {
    let site = gap.rust_dispatch.as_ref()?.caller.as_ref()?;
    Some(AuditSite {
        file: site.file.clone(),
        line: site.line,
    })
}

fn audit<'a>(
    gaps: &[CoverageGap],
    unresolved_imports: &[archkeel_model::UnresolvedImport],
    causes: &BTreeMap<String, Reason>,
    secondary: &BTreeMap<String, Vec<Reason>>,
    windows: &BTreeMap<String, Vec<archkeel_model::Window>>,
    links: impl Iterator<Item = (&'a String, &'a [String])>,
) -> Option<Audit> {
    let window_by_id: BTreeMap<_, _> = windows.values().flatten().map(|w| (&w.id, w)).collect();
    let gap_by_id: BTreeMap<_, _> = gaps.iter().map(|gap| (&gap.id, gap)).collect();
    let links: BTreeMap<_, _> = links.collect();
    let rules: BTreeSet<_> = causes
        .keys()
        .chain(windows.keys())
        .chain(links.keys().copied())
        .collect();
    let mut rows = Vec::new();
    for rule in rules {
        let inventory = windows.get(rule).into_iter().flatten();
        let linked = links.get(rule).into_iter().flat_map(|ids| *ids);
        let read = linked.filter_map(|id| window_by_id.get(id).copied());
        let mut visited = BTreeSet::new();
        for window in inventory.chain(read) {
            if !visited.insert(window.id.clone()) {
                continue;
            }
            let gap = gap_by_id.get(&window.id).copied();
            rows.push(AuditRow {
                rule: rule.clone(),
                blocker: window.cause.clone(),
                id: Some(window.id.clone()),
                evidence: window.evidence.clone(),
                site: gap.and_then(referring_site).or_else(|| {
                    window.file.as_ref().map(|file| AuditSite {
                        file: file.clone(),
                        line: window.line,
                    })
                }),
                route: gap.and_then(gap_route),
                uml: None,
                first_action: window.action,
            });
        }
        let Some(first) = causes.get(rule) else {
            continue;
        };
        let reasons = match secondary.get(rule).map(Vec::as_slice) {
            Some(reasons @ [primary, ..]) if primary == first => reasons,
            _ => std::slice::from_ref(first),
        };
        for reason in reasons {
            if let (Reason::Incomplete(Incomplete::UnknownImports(_)), [_, ..]) =
                (reason, unresolved_imports)
            {
                rows.extend(unresolved_imports.iter().map(|import| AuditRow {
                    rule: rule.clone(),
                    blocker: "Unresolved import".to_owned(),
                    id: Some(import.id.clone()),
                    evidence: import.evidence.clone(),
                    site: None,
                    route: Some(AuditRoute {
                        source: import.source.clone(),
                        target: import.target.clone(),
                        name: None,
                        withheld_at: None,
                    }),
                    uml: None,
                    first_action: "Provide the missing input for the referring site.",
                }));
            } else {
                audit_reason(&mut rows, rule, reason, gaps, &gap_by_id, &mut visited);
            }
        }
    }
    let total = Vec::len(&rows);
    (total > 0).then(|| {
        let mut rows = rows.into_iter();
        let pages = (0..total.div_ceil(AUDIT_PAGE_SIZE))
            .map(|_| rows.by_ref().take(AUDIT_PAGE_SIZE).collect())
            .collect();
        Audit { total, pages }
    })
}

fn audit_reason(
    rows: &mut Vec<AuditRow>,
    rule: &str,
    reason: &Reason,
    gaps: &[CoverageGap],
    gap_by_id: &BTreeMap<&String, &CoverageGap>,
    visited: &mut BTreeSet<String>,
) {
    if let Reason::Uml(UmlGap::Undecided {
        count,
        kinds,
        absent,
    }) = reason
    {
        audit_uml(rows, rule, *count, kinds, absent);
        return;
    }
    let imports = if let Reason::Interface(hold) = reason {
        hold.all_imports()
    } else if let Reason::NotComplete(Cause::ItemRoute(held)) = reason {
        std::slice::from_ref(held.as_ref())
    } else {
        &[]
    };
    if let [_, ..] = imports {
        rows.extend(imports.iter().map(|import| {
            let (class, withheld_at) = import.cause.as_ref().map_or((None, None), |(class, at)| {
                (
                    Some(archkeel_facts::vocab::RouteWithheld::as_str(*class)),
                    at.clone(),
                )
            });
            AuditRow {
                rule: rule.to_owned(),
                blocker: class.map_or_else(
                    || import.gap.to_string(),
                    |class| format!("{}: {class}", import.gap),
                ),
                id: None,
                evidence: import.evidence.clone(),
                site: None,
                route: Some(AuditRoute {
                    source: import.source.clone(),
                    target: import.target.clone(),
                    name: import.name.clone(),
                    withheld_at,
                }),
                uml: None,
                first_action: "Provide the missing route evidence for the import.",
            }
        }));
        return;
    }
    let ids = ids_of(&Held::of(reason), gaps);
    if Vec::is_empty(&ids) {
        rows.push(AuditRow {
            rule: rule.to_owned(),
            blocker: reason.to_string(),
            id: None,
            evidence: Vec::new(),
            site: None,
            route: None,
            uml: None,
            first_action: "Resolve the named blocker and run the scan again.",
        });
    }
    for id in ids {
        if !visited.insert(id.clone()) {
            continue;
        }
        let gap = gap_by_id.get(&id).copied();
        rows.push(AuditRow {
            rule: rule.to_owned(),
            blocker: gap.map_or_else(|| reason.to_string(), |gap| gap.title.clone()),
            evidence: gap.map_or_else(Vec::new, |gap| gap.evidence.clone()),
            site: gap.and_then(referring_site),
            route: gap.and_then(gap_route),
            uml: None,
            id: Some(id),
            first_action: "Provide the missing input for the referring site.",
        });
    }
}

fn audit_uml(
    rows: &mut Vec<AuditRow>,
    rule: &str,
    count: usize,
    kinds: &[String],
    absent: &[archkeel_model::AbsentSymbol],
) {
    for symbol in absent {
        let (cause, at) = symbol
            .cause
            .as_ref()
            .map_or((None, None), |(cause, at)| (Some(*cause), at.clone()));
        rows.push(AuditRow {
            rule: rule.to_owned(),
            blocker: "Absent UML symbol".to_owned(),
            id: None,
            evidence: Vec::new(),
            site: None,
            route: None,
            uml: Some(AuditUml::AbsentSymbol {
                symbol: symbol.symbol.clone(),
                module: symbol.module.clone(),
                cause,
                at,
            }),
            first_action: "Provide the missing source assessment for this UML symbol.",
        });
    }
    if let Some(count) = count.checked_sub(absent.len()).filter(|count| *count > 0) {
        rows.push(AuditRow {
            rule: rule.to_owned(),
            blocker: "Other undecided UML assessments".to_owned(),
            id: None,
            evidence: Vec::new(),
            site: None,
            route: None,
            uml: Some(AuditUml::UndecidedAssessments {
                count,
                kinds: kinds.to_vec(),
            }),
            first_action: "Provide the missing assessments for the UML target.",
        });
    }
}
