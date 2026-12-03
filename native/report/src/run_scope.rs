// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence rows for the scope holds of a run.

use std::collections::{BTreeMap, BTreeSet};

pub use archkeel_eval::RunScope;
use archkeel_model::{Cause, CoverageGap, Reason};
use serde::Serialize;

use crate::ruling::PublishedWindow;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ScopeLink {
    Window { rule: String },
    Door { rule: String },
}

impl ScopeLink {
    fn find(
        id: &String,
        windows: &BTreeMap<&String, &String>,
        doors: &BTreeMap<String, String>,
    ) -> Option<Self> {
        if let Some(rule) = windows.get(id) {
            return Some(Self::Window {
                rule: (*rule).clone(),
            });
        }
        doors.get(id).map(|rule| Self::Door { rule: rule.clone() })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum HoldKind {
    PairGaps,
    AllowedPairGaps,
    ScopedGaps,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
struct ScopeHold {
    kind: HoldKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pair: Option<(String, String)>,
    cause: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<ScopeLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(crate) struct ScopeHolds {
    complete: bool,
    count: usize,
    holds: Vec<ScopeHold>,
}

/// One hold from an evaluated rule, independent of its verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(crate) struct RuleHold {
    kind: archkeel_facts::reason::GapKind,
    reason: String,
    gap_ids: Vec<String>,
}

impl RuleHold {
    pub(crate) fn of(reason: &Reason) -> Self {
        Self {
            kind: archkeel_model::gap_kind(reason),
            reason: reason.to_string(),
            gap_ids: gap_ids(reason).cloned().collect(),
        }
    }
}

fn gap_ids(reason: &Reason) -> impl Iterator<Item = &String> {
    let pairs = match reason {
        Reason::NotComplete(Cause::PairGaps(pairs) | Cause::AllowedPairGaps(pairs)) => {
            Some(pairs.ids())
        }
        _ => None,
    };
    let scoped = match reason {
        Reason::NotComplete(Cause::ScopedGaps(scoped)) => Some(scoped.ids()),
        _ => None,
    };
    pairs
        .into_iter()
        .flatten()
        .flatten()
        .chain(scoped.into_iter().flatten())
}

/// Link a known gap only to a rule that holds its exact identity.
pub(crate) fn link_door(doors: &mut BTreeMap<String, String>, rule: &str, reason: &Reason) {
    for id in gap_ids(reason) {
        doors.entry(id.clone()).or_insert_with(|| rule.to_owned());
    }
}

impl ScopeHolds {
    pub(crate) fn of<'a>(
        reasons: &[Reason],
        gaps: impl IntoIterator<Item = &'a CoverageGap>,
        windows: &BTreeMap<String, Vec<PublishedWindow>>,
        doors: &BTreeMap<String, String>,
        complete: bool,
    ) -> Self {
        let gaps: BTreeMap<_, _> = gaps.into_iter().map(|gap| (gap.id.as_str(), gap)).collect();
        let inventory: BTreeMap<_, _> = windows
            .iter()
            .flat_map(|(rule, rows)| rows.iter().map(move |window| (&window.observed.id, rule)))
            .collect();
        let mut holds = BTreeSet::new();
        for reason in reasons {
            let kind = match reason {
                Reason::NotComplete(Cause::PairGaps(_)) => HoldKind::PairGaps,
                Reason::NotComplete(Cause::AllowedPairGaps(_)) => HoldKind::AllowedPairGaps,
                Reason::NotComplete(Cause::ScopedGaps(_)) => HoldKind::ScopedGaps,
                _ => HoldKind::Other,
            };
            let display = reason.to_string();
            let make = |id: Option<&String>, pair: Option<&(String, String)>| {
                let gap = id.and_then(|id| gaps.get(id.as_str())).copied();
                let endpoints = gap.and_then(|gap| gap.source.clone().zip(gap.module.clone()));
                let link = gap.and_then(|gap| ScopeLink::find(&gap.id, &inventory, doors));
                ScopeHold {
                    kind,
                    id: id.cloned(),
                    pair: pair.cloned().or(endpoints),
                    cause: gap.map_or_else(|| display.clone(), |gap| gap.title.clone()),
                    link,
                }
            };
            match reason {
                Reason::NotComplete(Cause::PairGaps(pairs) | Cause::AllowedPairGaps(pairs)) => {
                    holds.extend(
                        pairs
                            .pairs()
                            .iter()
                            .zip(pairs.ids())
                            .map(|(pair, id)| make(id.as_ref(), Some(pair))),
                    );
                }
                Reason::NotComplete(Cause::ScopedGaps(scoped)) => {
                    holds.extend(scoped.ids().iter().map(|id| make(Some(id), None)));
                }
                _ => {
                    holds.insert(make(None, None));
                }
            }
        }
        Self {
            complete,
            count: holds.len(),
            holds: holds.into_iter().collect(),
        }
    }
}

#[cfg(test)]
#[path = "run_scope_tests.rs"]
mod tests;
