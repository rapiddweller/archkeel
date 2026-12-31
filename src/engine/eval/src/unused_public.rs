// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `unused_public`: each public item that no other component uses is one violation (AD-670).
//!
//! Evaluate observed users and unresolved routes. A coverage or unresolved-target hold that can
//! hide a static user suppresses absence violations so missing evidence yields UNKNOWN (#3222).

use crate::direction::item_route_hold;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Doubt, Hygiene, Incomplete, PublicItem, Reason};

use crate::published::Unused;
use crate::violation::{Check, UnusedItem, Violation};

pub(crate) fn check(id: &str, unused: &[(&PublicItem, Unused<'_>)]) -> Check {
    let mut found = Check::default();
    let mut undecided = Vec::new();
    for &(item, observed) in unused {
        match observed {
            Unused::NoObservedUser => found.violations.push(violation(id, item)),
            Unused::UnprovenRoute(import) => found.holds.push(item_route_hold(import)),
            Unused::Undecided(why) => undecided.push((item, why)),
        }
    }
    if let Some((first, why)) = undecided.first() {
        let detail = format!(
            "{} public items have no proven user, and a use may exist that the facts do not show; \
             the first is {}:{} ({why})",
            undecided.len(),
            first.module,
            first.name,
        );
        found.holds.push(Reason::Hygiene(Hygiene::new(
            GapKind::UnusedPublicUndecided,
            detail,
        )));
    }
    found.violations.sort_by(|a, b| a.id().cmp(b.id()));
    found
}

/// Drop absence violations when missing coverage or a scoped doubt that can hide a static user
/// holds the rule. Witnessed non-`GlobalRead` runtime windows (`exec`, `importlib`) live in
/// `model.graph().windows()` and are excluded from `holds` by `gap_effects::held`, while
/// `GapEffect::GlobalRead` emits `Doubt::GlobalRead` and conservatively holds to `UNKNOWN`.
/// Symbol-only, layout, and runtime-window doubts cannot hide a static import user, so they keep
/// established `FAIL` findings (#3222).
pub(crate) fn suppress_on_coverage(
    rule: &archkeel_contract::Rule,
    found: &mut Check,
    holds: &[Reason],
) {
    if matches!(rule, archkeel_contract::Rule::UnusedPublic(_)) && coverage_hold(holds) {
        found.violations.clear();
    }
}

fn coverage_hold(holds: &[Reason]) -> bool {
    holds.iter().any(|reason| match reason {
        Reason::Incomplete(
            Incomplete::CoverageGaps { .. }
            | Incomplete::UnknownImports(_)
            | Incomplete::NoSourceFiles,
        ) => true,
        Reason::NotComplete(Cause::ScopedGaps(scoped)) => scoped.doubts().iter().any(|doubt| {
            matches!(
                doubt,
                Doubt::Edges(_) | Doubt::Code(_) | Doubt::EveryModule | Doubt::GlobalRead
            )
        }),
        _ => false,
    })
}

fn violation(rule: &str, item: &PublicItem) -> Violation {
    let subject = format!("{}:{}", item.module, item.name);
    Violation::UnusedPublic(Box::new(UnusedItem {
        id: stable_id("VIO", &[Part::Text(rule), Part::Text(&subject)]),
        rule: rule.to_owned(),
        module: item.module.clone(),
        name: item.name.clone(),
        kind: item.kind.word(),
        fact_id: item.fact_id.clone(),
        evidence: item.evidence.clone(),
    }))
}

#[cfg(test)]
#[path = "../tests/unit/unused_public_tests.rs"]
mod tests;
