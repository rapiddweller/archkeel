// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Copy only the import identities that an evaluated violation already cites.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_eval::{Cited, CycleStep, Outcome, Violation};

pub(crate) type Links = BTreeMap<String, BTreeSet<String>>;

pub(crate) fn add(links: &mut Links, outcome: &Outcome) {
    for violation in outcome.violations() {
        let rule = outcome.rule();
        match violation {
            Violation::OutsideScope { cited, .. }
            | Violation::Undeclared { cited, .. }
            | Violation::Forbidden { cited, .. }
            | Violation::Peer { cited, .. }
            | Violation::Unrequired { cited, .. }
            | Violation::PrivateImport { cited, .. } => link_cited(links, cited, rule),
            Violation::Publication(found) => link_cited(links, &found.cited, rule),
            Violation::Cycle(cycle) => {
                for import in &cycle.facts {
                    link(links, import, rule);
                }
            }
            Violation::Unassigned { .. }
            | Violation::FileSize(_)
            | Violation::SignatureMismatch(_)
            | Violation::NotAllowedChild { .. }
            | Violation::OuterLayer(_)
            | Violation::Construct(_)
            | Violation::UnusedPublic(_) => {}
        }
        let hops: &[CycleStep] = match violation {
            Violation::Forbidden { chain, .. } => chain,
            _ => &[],
        };
        for step in hops {
            for import in &step.imports {
                link(links, import, rule);
            }
        }
    }
}

fn link_cited(links: &mut Links, cited: &Cited, rule: &str) {
    if let Some(import) = cited.import() {
        link(links, import, rule);
    }
}

fn link(links: &mut Links, import: &str, rule: &str) {
    links
        .entry(import.to_owned())
        .or_default()
        .insert(rule.to_owned());
}
