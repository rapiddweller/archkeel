// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match contract approvals to the current runtime sites (AD-1810).

use std::collections::BTreeMap;

use archkeel_contract::{DecidedBy, TrojanHorseReach};
use archkeel_facts::data::TrojanHorseForm;
use archkeel_facts::envelope::Facts;
use archkeel_facts::vocab::SiteNamespace;
use serde::Serialize;

use crate::door_match::{trojan_horse, TrojanHorse};
use crate::door_reach::TrojanHorses;

/// The approved contract decision that a finding or a passing row uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct WindowDecision {
    /// The premise of the decision.
    pub premise_id: String,
    /// The role that made the decision.
    #[schemars(with = "String")]
    pub decided_by: DecidedBy,
    /// The role of the author.
    #[schemars(with = "String")]
    pub authored_by: DecidedBy,
    /// The person or agent role that approved the decision.
    pub approved_by: String,
    /// The ID of the pattern that accepted the site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pattern_id: Option<String>,
}

pub(crate) enum Decision {
    Approved(WindowDecision),
    Stale,
    Open,
}

pub(crate) fn file_decision(approval: &archkeel_contract::SiteApproval) -> Decision {
    if approval.is_approved() {
        Decision::Approved(WindowDecision {
            premise_id: approval.premise_id.as_text().to_owned(),
            decided_by: approval.decided_by,
            authored_by: approval.authored_by,
            approved_by: approval.approved_by.clone(),
            pattern_id: None,
        })
    } else {
        Decision::Stale
    }
}

pub(crate) fn decisions<'f>(
    is_window: impl Fn(&str) -> bool,
    declarations: &[TrojanHorseReach],
    matched: &TrojanHorses,
    facts: &'f Facts,
) -> BTreeMap<&'f str, Decision> {
    let candidates = declarations.iter().filter(|entry| *entry.user_code());
    let mut candidates = candidates.peekable();
    if candidates.peek().is_none() {
        return BTreeMap::new();
    }
    let sites: Vec<_> = facts
        .coverage
        .gaps
        .iter()
        .filter_map(trojan_horse)
        .collect();
    let mut decisions = BTreeMap::new();
    for entry in candidates {
        let Some(kind @ (TrojanHorseForm::Eval | TrojanHorseForm::Exec)) =
            TrojanHorseForm::of_word(entry.trojan_horse())
        else {
            continue;
        };
        let Some((site, exact)) = select(&sites, entry, kind) else {
            continue;
        };
        if !is_window(site.gap) {
            continue;
        }
        let path = facts
            .evidence
            .iter()
            .find(|evidence| {
                site.evidence
                    .first()
                    .is_some_and(|id| evidence.id.as_str() == id)
            })
            .map(|evidence| evidence.file.as_str());
        let decision = decide(entry, site, exact, path, matched);
        decisions
            .entry(site.gap)
            .and_modify(|prior| *prior = Decision::Open)
            .or_insert(decision);
    }
    decisions
}

// A related site can explain a stale entry, but only an exact unique match can close it.
fn select<'a, 'f>(
    sites: &'a [TrojanHorse<'f>],
    entry: &TrojanHorseReach,
    kind: TrojanHorseForm,
) -> Option<(&'a TrojanHorse<'f>, bool)> {
    let module = entry.module().as_text();
    let scope = entry.scope().as_deref();
    let statement = entry.statement().as_deref();
    let anchor = |site: &TrojanHorse<'_>| {
        scope.is_some()
            && scope == site.scope
            && statement.is_some()
            && statement == site.statement
            && site.form == Some(kind)
    };
    let mut exact = sites
        .iter()
        .filter(|site| site.module == module && anchor(site));
    if let Some(site) = exact.next() {
        return exact.next().is_none().then_some((site, true));
    }
    let mut related = sites.iter().filter(|site| {
        anchor(site)
            || (site.module == module
                && (scope.is_some() && scope == site.scope
                    || *entry.line() == Some(u64::from(site.line))))
    });
    let site = related.next()?;
    related.next().is_none().then_some((site, false))
}

fn decide(
    entry: &TrojanHorseReach,
    site: &TrojanHorse<'_>,
    exact: bool,
    path: Option<&str>,
    matched: &TrojanHorses,
) -> Decision {
    let approval = entry.approval();
    let (
        Some(authored_by),
        Some(decided_by),
        Some(approved_by),
        Some(premise_id),
        Some(expected_path),
        Some(digest_matches),
    ) = (
        *approval.authored_by(),
        *approval.decided_by(),
        approval.approved_by(),
        approval.premise_id(),
        approval.path().as_deref(),
        *approval.digest_matches(),
    )
    else {
        return Decision::Open;
    };
    if entry.scope().is_none() || entry.statement().is_none() || !entry.covers().is_empty() {
        return Decision::Open;
    }
    if !exact || !digest_matches || path != Some(expected_path) {
        return Decision::Stale;
    }
    // Annotation evaluation can also have the Eval form, but has no call namespace.
    if !matches!(
        site.namespace,
        Some(SiteNamespace::Fresh | SiteNamespace::Unknown)
    ) || !matched
        .of_gap(site.gap)
        .is_some_and(|applied| applied.id == entry.id().as_text())
    {
        return Decision::Open;
    }
    Decision::Approved(WindowDecision {
        premise_id: premise_id.clone(),
        decided_by,
        authored_by,
        approved_by: approved_by.clone(),
        pattern_id: None,
    })
}
