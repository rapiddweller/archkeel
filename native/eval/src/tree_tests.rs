// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The readers of the outcomes of a run over the frozen H-typescript reply, for the other test files.

use crate::Verdict;
use archkeel_model::{Cause, Reason};

use crate::{Outcome, Violation};

pub(crate) const D: &str = "shop.src.domain";
pub(crate) const ORDER: &str = "shop.src.domain.order_x2e_ts";
pub(crate) const REPO: &str = "shop.src.domain.repository_x2e_ts";
pub(crate) const INDEX: &str = "shop.src.domain.index_x2e_ts";

pub(crate) fn find<'a>(outcomes: &'a [Outcome], rule: &str) -> Option<&'a Outcome> {
    outcomes.iter().find(|outcome| outcome.rule() == rule)
}

/// The verdict word and the reason of a rule.
pub(crate) fn verdict(outcomes: &[Outcome], rule: &str) -> (String, Option<Reason>) {
    let decision = find(outcomes, rule).map(Outcome::decision);
    let word = decision.map_or("NONE", |d| match d.verdict() {
        Verdict::Pass(_) => "PASS",
        Verdict::Fail => "FAIL",
        Verdict::Unknown => "UNKNOWN",
    });
    (word.to_owned(), decision.and_then(|d| d.reason().cloned()))
}

/// The import or module that each violation of a rule cites.
pub(crate) fn rows(outcomes: &[Outcome], rule: &str) -> Vec<String> {
    let cite = |violation: &Violation| match violation {
        Violation::FileSize(row) => row.path.clone(),
        Violation::Unassigned { name, .. } => name.clone(),
        Violation::NotAllowedChild { child, .. } => child.clone(),
        Violation::OutsideScope { cited, .. }
        | Violation::Undeclared { cited, .. }
        | Violation::Forbidden { cited, .. }
        | Violation::Peer { cited, .. }
        | Violation::Unrequired { cited, .. }
        | Violation::PrivateImport { cited, .. } => {
            format!(
                "{} -> {}",
                short(&cited.source_module),
                short(&cited.target_module)
            )
        }
        Violation::Publication(found) => found.name.clone(),
        Violation::OuterLayer(layered) => layered.id.clone(),
        Violation::Cycle(..) => "cycle".to_owned(),
        Violation::Construct(row) => row.owner.clone(),
        Violation::UnusedPublic(row) => row.name.clone(),
    };
    find(outcomes, rule).map_or_else(Vec::new, |o| o.violations().iter().map(cite).collect())
}

/// The last segment of a module name without its suffix (`index`).
pub(crate) fn short(name: &str) -> String {
    let last = name.rsplit('.').next().unwrap_or(name);
    last.trim_end_matches("_x2e_ts").to_owned()
}

pub(crate) fn not_complete(cause: Cause) -> Reason {
    Reason::NotComplete(cause)
}
