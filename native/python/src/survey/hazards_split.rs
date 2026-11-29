// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use std::collections::HashSet;

use super::binders::Binders;
use super::hazards::{
    bindings, comprehension_trojans, sites, table, Site, Split, BUILTINS, DYNAMIC, LITERAL,
};
use super::lazy_cover::{Lazy, Load};
use super::literal;
use crate::module::Module;

#[cfg(test)]
#[path = "inert_texts_tests.rs"]
mod inert_texts_tests;

/// The sites that the lazy import proof covers (`lazy.rs`) are no hazard when `lazy` is given.
pub(super) fn split(
    modules: &[Module],
    binders: &[Binders],
    (lazy, replaced): (Option<&[Lazy]>, &[literal::Loader]),
    local_literals: bool,
) -> Split {
    let (mut literals, mut found) = (Vec::new(), Vec::new());
    let bindings: Vec<_> = modules
        .iter()
        .map(|module| bindings(&module.tree))
        .collect();
    let reexports = table(bindings.iter());
    for (index, (module, binders)) in modules.iter().zip(binders).enumerate() {
        let facts = binders.proof_facts(&BUILTINS);
        let mut proof = literal::Proof::of(&module.tree, binders).without_replacements(replaced);
        proof.prove_local(&module.tree, local_literals);
        let covered = lazy.map(|all| &all[index]);
        let start = literals.len();
        let named = comprehension_trojans((&module.tree, &module.name), &facts, &reexports);
        let named = named
            .into_iter()
            .map(|(name, at)| Site::plain(DYNAMIC, name, at));
        for site in sites(&module.tree, proof, binders, &reexports)
            .into_iter()
            .chain(named)
        {
            if site.kind == LITERAL {
                literals.push((
                    index,
                    Load {
                        range: site.range,
                        target: site.detail,
                        fixed: true,
                    },
                ));
                continue;
            }
            let exempt = covered.iter().flat_map(|item| &item.exempt);
            if exempt
                .into_iter()
                .any(|range| range.contains_range(site.range))
            {
                continue;
            }
            found.push((index, site));
        }
        let direct: HashSet<_> = literals[start..]
            .iter()
            .map(|(_, load)| load.range)
            .collect();
        for load in covered.iter().flat_map(|item| &item.targets) {
            if !direct.contains(&load.range) {
                literals.push((index, load.clone()));
            }
        }
    }
    (literals, found)
}
