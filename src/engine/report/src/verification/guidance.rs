// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Direct guidance strings for verification findings and UNKNOWN rules (#3254).

use std::collections::BTreeMap;

use archkeel_model::{Cause, Incomplete, Reason, UmlGap};

use super::wire::{BlockerTag, ExplainPart};
use crate::rule_publication::RulePublication;

pub(super) fn window_actions(publication: &RulePublication) -> BTreeMap<&str, &str> {
    publication
        .windows
        .values()
        .flatten()
        .map(|window| (window.observed.id.as_str(), window.observed.action))
        .collect()
}

fn written_first_action(reason: &Reason) -> Option<&'static str> {
    let Reason::NotComplete(Cause::WrittenSites(sites)) = reason else {
        return None;
    };
    sites.first().map(|site| {
        if site.written_cause.is_some() {
            "Inspect the compiler binding for this written site."
        } else {
            "Inspect the binding and the route of this written site."
        }
    })
}

pub(super) fn unknown_guidance(
    rule: &str,
    (publication, causes, holds): (
        &RulePublication,
        &BTreeMap<String, Reason>,
        &BTreeMap<String, Vec<Reason>>,
    ),
    window_actions: &BTreeMap<&str, &str>,
    explain: Option<&ExplainPart>,
) -> Option<String> {
    if let Some(window) = publication.windows.get(rule).and_then(|rows| rows.first()) {
        return Some(window.observed.action.to_owned());
    }
    if let Some(action) = publication.rule_windows.get(rule).and_then(|linked| {
        linked
            .ids
            .iter()
            .find_map(|id| window_actions.get(id.as_str()).copied())
    }) {
        return Some(action.to_owned());
    }
    let cause = causes.get(rule);
    if !matches!(cause, Some(Reason::NotComplete(Cause::WrittenSites(_)))) {
        if let Some(action) = holds
            .get(rule)
            .into_iter()
            .flatten()
            .find_map(written_first_action)
        {
            return Some(action.to_owned());
        }
    }
    let reason = cause?;
    let action = match reason {
        Reason::Incomplete(Incomplete::UnknownImports(_))
            if explain.is_some_and(|part| {
                part.blockers.iter().any(|row| {
                    row.kind == BlockerTag::UnresolvedImport
                        && row.rules.iter().any(|name| name == rule)
                })
            }) =>
        {
            "Provide the missing input for the referring site."
        }
        Reason::Uml(UmlGap::Undecided { count, absent, .. }) => {
            if !absent.is_empty() {
                "Provide the missing source assessment for this UML symbol."
            } else if count.checked_sub(absent.len()).is_some_and(|rest| rest > 0) {
                "Provide the missing assessments for the UML target."
            } else {
                return None;
            }
        }
        Reason::NotComplete(Cause::WrittenSites(_)) => written_first_action(reason)?,
        Reason::Interface(hold) if hold.total() > 0 => {
            "Provide the missing route evidence for the import."
        }
        Reason::NotComplete(Cause::ItemRoute(_)) => {
            "Provide the missing route evidence for the import."
        }
        _ if explain
            .and_then(|part| part.holds.rules.get(rule))
            .is_some_and(|held| !held.gaps.is_empty()) =>
        {
            "Provide the missing input for the referring site."
        }
        _ => "Resolve the named blocker and run the scan again.",
    };
    Some(action.to_owned())
}
