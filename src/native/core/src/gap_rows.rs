// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The gap rows of the frame: one row for each rule without a decision, with the word that the shell reads.

use archkeel_model::{Hygiene, Reason};
use archkeel_report::{RuleReasons, Ruling};
use serde::Serialize;

/// One gap of the result, with the word that the shell reads (AD-546).
#[derive(Debug, Serialize, ::schemars::JsonSchema)]
pub(crate) struct GapRow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) part: Option<String>,
    pub(crate) kind: archkeel_facts::reason::GapKind,
    pub(crate) subject: String,
    pub(crate) reason: String,
    /// What the user can do about the gap, when its kind has more than one answer (#1963).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) action: Option<&'static str>,
}

/// The gaps of the rules without a decision, each with its kind from the typed reason.
pub(crate) fn gap_rows(ruling: &Ruling) -> Vec<GapRow> {
    match ruling.unsupported() {
        RuleReasons::All(text) => vec![GapRow {
            part: None,
            kind: ruling
                .contract_kind()
                .unwrap_or(archkeel_facts::reason::GapKind::Other),
            subject: "the whole contract".to_owned(),
            reason: text.clone(),
            action: None,
        }],
        RuleReasons::Each(rules) => rules
            .iter()
            .map(|(rule, text)| GapRow {
                part: None,
                kind: ruling.causes().get(rule).map_or(
                    archkeel_facts::reason::GapKind::Other,
                    archkeel_model::gap_kind,
                ),
                subject: rule.clone(),
                reason: text.clone(),
                action: action_of(ruling.causes().get(rule)),
            })
            .collect(),
    }
}

/// The action word that the hygiene reason of a gap asks for, if it has one.
fn action_of(cause: Option<&Reason>) -> Option<&'static str> {
    match cause {
        Some(Reason::Hygiene(found)) => {
            let found: &Hygiene = found;
            found.action()
        }
        _ => None,
    }
}
