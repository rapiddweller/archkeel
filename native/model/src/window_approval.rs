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

pub(crate) fn file_decisions<'f>(
    facts: &'f Facts,
    approvals: &[archkeel_contract::SiteApproval],
) -> BTreeMap<&'f str, Decision> {
    let mut decisions = BTreeMap::new();
    for gap in &facts.coverage.gaps {
        let data = gap.data.data();
        let Some(path) = data.file.as_deref() else {
            continue;
        };
        if !data.runtime_hazard
            || gap.id.as_str() != archkeel_facts::identity::outside_script_id(path)
        {
            continue;
        }
        for approval in approvals {
            if approval.kind != archkeel_contract::SiteKind::TypescriptOutsideScript
                || approval.path != path
            {
                continue;
            }
            decisions.insert(gap.id.as_str(), file_decision(approval));
        }
    }
    decisions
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

#[cfg(test)]
#[test]
fn file_approval_matches_only_the_exact_outside_script() {
    use archkeel_facts::identity::{outside_script_id, sha256_hex};
    use archkeel_facts::ids::FactId;
    use archkeel_facts::{GapFact, Record};
    use serde_json::json;

    let mut entry = json!({
        "id": "SITE-1", "path": "outside/boot.js",
        "kind": "typescript_outside_script", "premise_id": "P-SITE",
        "rationale": "The reviewed file has a bounded effect.",
        "authored_by": "agent", "decided_by": "agent", "approved_by": "lead"
    });
    entry.sort_all_objects();
    entry["entry_digest"] = json!(sha256_hex(&serde_json::to_vec(&entry).unwrap()));
    let approval: archkeel_contract::SiteApproval = serde_json::from_value(entry).unwrap();
    let mut facts = crate::edges::tests::golden().unwrap().facts;
    facts.coverage.gaps.clear();
    let mut data = GapFact::resolution("outside write", "app.main");
    // A different gap kind leaves the site unmarked, and the approved assertion below fails.
    if let GapFact::SourceResolutionGap(site) = &mut data {
        site.file = Some("outside/boot.js".to_owned());
        site.runtime_hazard = true;
    }
    facts.coverage.gaps.push(Record::unknown(
        FactId::new(outside_script_id("outside/boot.js")),
        "outside write",
        None,
        "app.main",
        data,
    ));
    assert!(matches!(
        file_decisions(&facts, std::slice::from_ref(&approval))
            .values()
            .next(),
        Some(Decision::Approved(_))
    ));
    if let GapFact::SourceResolutionGap(site) = &mut facts.coverage.gaps[0].data {
        site.file = Some("outside/other.js".to_owned());
    }
    facts.coverage.gaps[0].id = FactId::new(outside_script_id("outside/other.js"));
    assert!(file_decisions(&facts, std::slice::from_ref(&approval)).is_empty());
    if let GapFact::SourceResolutionGap(site) = &mut facts.coverage.gaps[0].data {
        site.file = Some("outside/boot.js".to_owned());
        site.runtime_hazard = false;
    }
    facts.coverage.gaps[0].id = FactId::new(outside_script_id("outside/boot.js"));
    assert!(file_decisions(&facts, &[approval]).is_empty());
}
