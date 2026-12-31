// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deduplicated blocker rows for the three kinds not published elsewhere in the frame (AD-2270).
//! Each distinct blocker appears once with its sorted rule IDs.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::door::UnresolvedCause;
use archkeel_facts::vocab::RouteWithheld;
use archkeel_model::{Cause, CoverageGap, HeldImport, Incomplete, Reason, UnresolvedImport};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(super) struct BlockerRow {
    #[serde(flatten)]
    blocker: BlockerKind,
    rules: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, ::schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum BlockerKind {
    WrittenSite {
        written_cause: WrittenCause,
        source: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        evidence: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    UnresolvedImport {
        id: String,
        route: BlockerRoute,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        evidence: Vec<String>,
    },
    ItemRoute {
        gap: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<RouteWithheld>,
        route: BlockerRoute,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        evidence: Vec<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, ::schemars::JsonSchema)]
#[serde(untagged)]
enum WrittenCause {
    Compiler(UnresolvedCause),
    Unattributed(UnattributedCause),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum UnattributedCause {
    CauseNotRecorded,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, ::schemars::JsonSchema)]
struct BlockerRoute {
    source: String,
    target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    withheld_at: Option<String>,
}

impl BlockerKind {
    fn written(site: &HeldImport) -> Self {
        Self::WrittenSite {
            written_cause: site.written_cause.map_or(
                WrittenCause::Unattributed(UnattributedCause::CauseNotRecorded),
                WrittenCause::Compiler,
            ),
            source: site.source.clone(),
            name: site.name.clone(),
            evidence: site.evidence.clone(),
            id: site.site_id.clone(),
        }
    }

    fn unresolved(import: &UnresolvedImport) -> Self {
        Self::UnresolvedImport {
            id: import.id.clone(),
            route: BlockerRoute {
                source: import.source.clone(),
                target: import.target.clone(),
                name: None,
                withheld_at: None,
            },
            evidence: import.evidence.clone(),
        }
    }

    fn item_route(held: &HeldImport) -> Self {
        Self::ItemRoute {
            gap: held.gap.to_string(),
            cause: held.cause.as_ref().map(|(cause, _)| *cause),
            route: BlockerRoute {
                source: held.source.clone(),
                target: held.target.clone(),
                name: held.name.clone(),
                withheld_at: held.cause.as_ref().and_then(|(_, at)| at.clone()),
            },
            evidence: held.evidence.clone(),
        }
    }
}

fn into_rows(merged: BTreeMap<BlockerKind, BTreeSet<String>>) -> Vec<BlockerRow> {
    merged
        .into_iter()
        .map(|(blocker, rules)| BlockerRow {
            blocker,
            rules: rules.into_iter().collect(),
        })
        .collect()
}

fn record_written(
    merged: &mut BTreeMap<BlockerKind, BTreeSet<String>>,
    rule: &str,
    reason: &Reason,
) {
    let Reason::NotComplete(Cause::WrittenSites(sites)) = reason else {
        return;
    };
    for site in sites {
        merged
            .entry(BlockerKind::written(site))
            .or_default()
            .insert(rule.to_owned());
    }
}

fn record_unresolved(
    merged: &mut BTreeMap<BlockerKind, BTreeSet<String>>,
    rule: &str,
    imports: &[UnresolvedImport],
) {
    for import in imports {
        merged
            .entry(BlockerKind::unresolved(import))
            .or_default()
            .insert(rule.to_owned());
    }
}

fn record_gap_unresolved(
    merged: &mut BTreeMap<BlockerKind, BTreeSet<String>>,
    rule: &str,
    ids: Vec<String>,
    gap_by_id: &BTreeMap<&String, &CoverageGap>,
) {
    for id in ids {
        if let Some(gap) = gap_by_id.get(&id) {
            record_unresolved(merged, rule, &gap.unresolved_imports);
        }
    }
}

fn record_reason(
    merged: &mut BTreeMap<BlockerKind, BTreeSet<String>>,
    rule: &str,
    reason: &Reason,
    gap_ids_of: &impl Fn(&Reason) -> Vec<String>,
    gap_by_id: &BTreeMap<&String, &CoverageGap>,
    unresolved_imports: &[UnresolvedImport],
) {
    match reason {
        Reason::NotComplete(Cause::WrittenSites(_)) => {
            record_written(merged, rule, reason);
        }
        Reason::NotComplete(Cause::ItemRoute(held)) => {
            merged
                .entry(BlockerKind::item_route(held))
                .or_default()
                .insert(rule.to_owned());
        }
        Reason::Incomplete(Incomplete::UnknownImports(_)) if !unresolved_imports.is_empty() => {
            record_unresolved(merged, rule, unresolved_imports);
        }
        Reason::Unsupported(_)
        | Reason::TooManyRows(_)
        | Reason::MissingInput(_)
        | Reason::MissingSource(_)
        | Reason::Incomplete(_)
        | Reason::NoSubjects
        | Reason::UncitedChild(_)
        | Reason::Refused(_)
        | Reason::NotComplete(_)
        | Reason::Interface(_)
        | Reason::Hygiene(_)
        | Reason::Uml(_) => {
            record_gap_unresolved(merged, rule, gap_ids_of(reason), gap_by_id);
        }
    }
}

pub(super) fn collect_blockers(
    gaps: &[CoverageGap],
    unresolved_imports: &[UnresolvedImport],
    causes: &BTreeMap<String, Reason>,
    rule_holds: &BTreeMap<String, Vec<Reason>>,
    gap_ids_of: impl Fn(&Reason) -> Vec<String>,
) -> Vec<BlockerRow> {
    let gap_by_id: BTreeMap<_, _> = gaps.iter().map(|gap| (&gap.id, gap)).collect();
    let rules: BTreeSet<_> = causes.keys().chain(rule_holds.keys()).collect();
    let mut merged: BTreeMap<BlockerKind, BTreeSet<String>> = BTreeMap::new();
    for rule in rules {
        if let Some(reason) = causes.get(rule) {
            record_reason(
                &mut merged,
                rule,
                reason,
                &gap_ids_of,
                &gap_by_id,
                unresolved_imports,
            );
        }
        for reason in rule_holds.get(rule).into_iter().flatten() {
            record_reason(
                &mut merged,
                rule,
                reason,
                &gap_ids_of,
                &gap_by_id,
                unresolved_imports,
            );
        }
    }
    into_rows(merged)
}

pub(super) fn join_blockers(target: &mut Vec<BlockerRow>, other: Vec<BlockerRow>) {
    if other.is_empty() {
        return;
    }
    let mut merged: BTreeMap<BlockerKind, BTreeSet<String>> = BTreeMap::new();
    for row in target.drain(..).chain(other) {
        merged.entry(row.blocker).or_default().extend(row.rules);
    }
    *target = into_rows(merged);
}

#[cfg(test)]
#[path = "../../../tests/unit/ruling/explain/blockers_tests.rs"]
mod tests;
