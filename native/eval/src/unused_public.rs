// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `unused_public`: each public item that no other component uses is one violation (AD-670).
//!
//! Evaluate observed users and unresolved routes. Keep a finding and an independent hold together.

use crate::direction::item_route_hold;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Hygiene, PublicItem, Reason};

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
