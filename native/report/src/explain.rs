// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Rule shapes, cycle paths, gap links and reasons, without changing verdicts (AD-484).
//! Each budgeted list keeps its exact total and marks truncation.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{head_of, Rule};
use archkeel_eval::{Outcome, Violation};
use archkeel_model::{
    shape, Cause, CoverageGap, Incomplete, Model, PairOrigin, Reason, Shape, UmlGap,
};
use serde::Serialize;

#[path = "explain_audit.rs"]
mod audit_rows;
#[path = "explain_cycles.rs"]
mod cycles;
#[path = "explain_gap_index.rs"]
mod gap_index;
#[path = "explain_interface.rs"]
mod interface;
#[path = "explain_limits.rs"]
mod limits;
use audit_rows::{audit_uml, gap_holds, route_blocker, written_rows, Audit, AuditRow, GapHolds};
use cycles::Cycles;
use interface::{distinct, interface_value, origin_counts, uml_value};
use limits::{budgets_schema, version_schema, Budgets, BUDGETS, MAX_GAPS, MAX_HELD, VERSION};

use crate::why::WhyUnknown;

/// The shape of one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(crate) struct RuleShape {
    kind: &'static str,
    direction: &'static str,
    source: Vec<String>,
    target: Vec<String>,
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
    secondary: BTreeMap<String, Vec<Reason>>,
    /// The unresolved written sites of each rule that reads them, whatever its verdict.
    written: BTreeMap<String, Reason>,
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
            found.insert(rule.clone(), cycles.declarations());
        }
        (pairs, found)
    }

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
        let violations = outcome.violations().iter().enumerate();
        let paths = violations.filter_map(|(index, violation)| {
            let Violation::Cycle(cycle) = violation else {
                return None;
            };
            Some((index, cycle.as_ref()))
        });
        if let Some(cycles) = Cycles::of(paths, model.graph().trojan_horses().applied()) {
            self.cycles.insert(id.to_owned(), cycles);
        }
    }

    pub(crate) fn written(&mut self, rule: &str, reason: Reason) {
        self.written.insert(rule.to_owned(), reason);
    }

    pub(crate) fn secondary(&mut self, rule: &str, primary: &Reason, reasons: Vec<Reason>) {
        if let [first, _, ..] = reasons.as_slice() {
            if first == primary {
                self.secondary.insert(rule.to_owned(), reasons);
            }
        }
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

/// The gap IDs that the rule reason holds.
fn ids_of(held: &Held, gaps: &[CoverageGap]) -> Vec<String> {
    match held.kind {
        HoldKind::CoverageGaps => gap_index::whole_ids(gaps),
        HoldKind::PairGaps | HoldKind::AllowedPairGaps => gap_index::pair_ids(&held.pairs, gaps),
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
            (&self.secondary, &self.written),
            windows,
            links,
        );
        let compiler = gap_index::Compiler::of(gaps);
        let mut held_by_rule: BTreeMap<String, RuleHolds> = BTreeMap::new();
        let mut rules_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (rule, reason) in causes {
            let held = Held::of(reason);
            let ids = ids_of(&held, gaps);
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
            let scoped = if held.kind == HoldKind::ScopedGaps {
                &ids[..]
            } else {
                &[]
            };
            let rust_dispatch_counts = compiler.counts(&held.pairs, scoped);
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
                            rust_dispatch: compiler.pair(source, target),
                        })
                        .collect(),
                    rust_dispatch_counts,
                    total,
                    truncated: total > MAX_HELD,
                    unnamed_imports: held.unnamed_imports,
                    origins: origin_counts(&held.pairs),
                    interface: held.interface,
                    uml: held.uml,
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

fn audit<'a>(
    gaps: &[CoverageGap],
    unresolved_imports: &[archkeel_model::UnresolvedImport],
    causes: &BTreeMap<String, Reason>,
    (secondary, written): (&BTreeMap<String, Vec<Reason>>, &BTreeMap<String, Reason>),
    windows: &BTreeMap<String, Vec<archkeel_model::Window>>,
    links: impl Iterator<Item = (&'a String, &'a [String])>,
) -> Option<Audit> {
    let window_by_id: BTreeMap<_, _> = windows.values().flatten().map(|w| (&w.id, w)).collect();
    let gap_by_id: BTreeMap<_, _> = gaps.iter().map(|gap| (&gap.id, gap)).collect();
    let links: BTreeMap<_, _> = links.collect();
    let rules: BTreeSet<_> = causes
        .keys()
        .chain(windows.keys())
        .chain(written.keys())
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
            rows.push(AuditRow::window(rule, window, gap));
        }
        let Some(first) = causes.get(rule) else {
            if let Some(held) = written.get(rule) {
                written_rows(&mut rows, rule, held);
            }
            continue;
        };
        let reasons = match secondary.get(rule).map(Vec::as_slice) {
            Some(reasons @ [primary, ..]) if primary == first => reasons,
            _ => std::slice::from_ref(first),
        };
        let listed = reasons
            .iter()
            .any(|reason| matches!(reason, Reason::NotComplete(Cause::WrittenSites(_))));
        if let (false, Some(held)) = (listed, written.get(rule)) {
            written_rows(&mut rows, rule, held);
        }
        for reason in reasons {
            if let (Reason::Incomplete(Incomplete::UnknownImports(_)), [_, ..]) =
                (reason, unresolved_imports)
            {
                rows.extend(AuditRow::unresolved(rule, unresolved_imports));
            } else {
                audit_reason(&mut rows, rule, reason, gaps, &gap_by_id, &mut visited);
            }
        }
    }
    Audit::of(rows)
}

fn audit_reason(
    rows: &mut Vec<AuditRow>,
    rule: &str,
    reason: &Reason,
    gaps: &[CoverageGap],
    gap_by_id: &BTreeMap<&String, &CoverageGap>,
    visited: &mut BTreeSet<String>,
) {
    let imports = match reason {
        Reason::Uml(UmlGap::Undecided {
            count,
            kinds,
            absent,
        }) => return audit_uml(rows, rule, *count, kinds, absent),
        Reason::NotComplete(Cause::WrittenSites(_)) => return written_rows(rows, rule, reason),
        Reason::Interface(hold) => hold.all_imports(),
        Reason::NotComplete(Cause::ItemRoute(held)) => std::slice::from_ref(held.as_ref()),
        Reason::Unsupported(_)
        | Reason::TooManyRows(_)
        | Reason::MissingInput(_)
        | Reason::MissingSource(_)
        | Reason::Incomplete(_)
        | Reason::NoSubjects
        | Reason::UncitedChild(_)
        | Reason::Refused(_)
        | Reason::NotComplete(_)
        | Reason::Hygiene(_)
        | Reason::Uml(_) => &[],
    };
    if !imports.is_empty() {
        return rows.extend(imports.iter().map(|import| {
            let (blocker, at) = route_blocker(import.gap, import.cause.as_ref());
            let (source, target) = (&import.source, &import.target);
            AuditRow::import(
                rule,
                blocker,
                &import.evidence,
                source,
                target,
                import.name.as_deref(),
                at,
            )
        }));
    }
    let ids = ids_of(&Held::of(reason), gaps);
    if ids.is_empty() {
        rows.push(AuditRow::reason(rule, reason.to_string()));
    }
    for id in ids {
        if !visited.insert(id.clone()) {
            continue;
        }
        let gap = gap_by_id.get(&id).copied();
        let blocker = gap.map_or_else(|| reason.to_string(), |gap| gap.title.clone());
        rows.push(AuditRow::gap(rule, blocker, id, gap));
    }
}
