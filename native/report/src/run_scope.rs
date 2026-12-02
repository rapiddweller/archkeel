// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scope of a run as a type: complete, or open with the reason that holds back each PASS.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_model::{Cause, CoverageGap, Reason, Window};
use serde::Serialize;

/// The scope of a run: complete, or open with the reason that holds back each PASS. The frame
/// writes the word `complete` or the text of the reason (AD-564).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunScope {
    /// Every part of the scope is proven.
    Complete,
    /// The scope is not proven, for this reason.
    Open(Reason),
}

impl RunScope {
    /// True when every part of the scope is proven.
    pub(crate) fn is_complete(&self) -> bool {
        matches!(self, RunScope::Complete)
    }

    /// The word of the frame: `complete`, or the text of the reason.
    pub(crate) fn word(&self) -> String {
        match self {
            RunScope::Complete => "complete".to_owned(),
            RunScope::Open(reason) => reason.to_string(),
        }
    }
}

impl schemars::JsonSchema for RunScope {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "RunScope".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl Serialize for RunScope {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.word())
    }
}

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

/// Link a known gap only to a rule that holds its exact identity.
pub(crate) fn link_door(doors: &mut BTreeMap<String, String>, rule: &str, reason: &Reason) {
    let mut add = |id: &String| {
        doors.entry(id.clone()).or_insert_with(|| rule.to_owned());
    };
    match reason {
        Reason::NotComplete(Cause::PairGaps(pairs) | Cause::AllowedPairGaps(pairs)) => {
            pairs.ids().iter().flatten().for_each(&mut add);
        }
        Reason::NotComplete(Cause::ScopedGaps(scoped)) => scoped.ids().iter().for_each(add),
        _ => {}
    }
}

impl ScopeHolds {
    pub(crate) fn of<'a>(
        reasons: &[Reason],
        gaps: impl IntoIterator<Item = &'a CoverageGap>,
        windows: &BTreeMap<String, Vec<Window>>,
        doors: &BTreeMap<String, String>,
        complete: bool,
    ) -> Self {
        let gaps: BTreeMap<_, _> = gaps.into_iter().map(|gap| (gap.id.as_str(), gap)).collect();
        let inventory: BTreeMap<_, _> = windows
            .iter()
            .flat_map(|(rule, rows)| rows.iter().map(move |window| (&window.id, rule)))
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
