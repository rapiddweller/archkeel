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
use archkeel_model::{Hygiene, Incomplete, Model, PublicItem, Reason};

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

/// Drop absence violations when missing coverage or a non-window gap effect that can hide a
/// static user (`Edges`, `Modules`, `EveryModule`) holds the rule. Witnessed runtime windows live
/// in `model.graph().windows()` and keep `FAIL`. `Symbols`, `Layout`, and runtime-only
/// `GlobalRead` leave written static import users observable, so they keep established `FAIL`
/// findings alongside their holds (#3222).
pub(crate) fn suppress_on_coverage(
    model: &Model,
    rule: &archkeel_contract::Rule,
    found: &mut Check,
    holds: &[Reason],
) {
    if !matches!(rule, archkeel_contract::Rule::UnusedPublic(_)) {
        return;
    }
    let rule_suppressed =
        coverage_hold(holds) || crate::gap_effects::hides_static_user(model, rule);
    if !rule_suppressed {
        return;
    }
    // Scope suppression to each violation's originating profile so a gap in one profile cannot
    // erase an independent unused_public FAIL from another profile with complete evidence (#3222).
    found.violations.retain(|violation| match violation {
        Violation::UnusedPublic(item) => match model.graph().evidence_of(&item.module) {
            Some(graph) => {
                !crate::proof::has_coverage_hold(model.contract(), graph)
                    && !crate::gap_effects::graph_hides_static_user(model, rule, graph)
            }
            None => false,
        },
        _ => true,
    });
}

fn coverage_hold(holds: &[Reason]) -> bool {
    holds.iter().any(|reason| {
        matches!(
            reason,
            Reason::Incomplete(
                Incomplete::CoverageGaps { .. }
                    | Incomplete::UnknownImports(_)
                    | Incomplete::NoSourceFiles
            )
        )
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
