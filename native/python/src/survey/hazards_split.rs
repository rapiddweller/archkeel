// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use super::binders::Binders;
use super::hazards::{
    bindings, comprehension_trojans, sites, table, Site, Split, BUILTINS, DYNAMIC, LITERAL,
};
use super::lazy_cover::Lazy;
use super::literal;
use crate::module::Module;

#[cfg(test)]
#[path = "inert_texts_tests.rs"]
mod inert_texts_tests;

/// The sites that the lazy import proof covers (`lazy.rs`) are no hazard when `lazy` is given.
pub(super) fn split(
    modules: &[Module],
    binders: &[Binders],
    (lazy, replaced): (Option<&[Lazy]>, bool),
    local_literals: bool,
) -> Split {
    let (mut literals, mut found) = (Vec::new(), Vec::new());
    let items: Vec<_> = modules
        .iter()
        .zip(binders)
        .map(|(m, b)| (&m.tree, b.unique(), bindings(&m.tree)))
        .collect();
    let reexports = table(items.iter().map(|(_, _, bound)| bound));
    for (index, (module, binders)) in modules.iter().zip(binders).enumerate() {
        let facts = binders.proof_facts(&BUILTINS);
        let mut proof = literal::Proof::of(&module.tree, binders).without_replaced_loader(replaced);
        proof.prove_local(&module.tree, local_literals);
        let covered = lazy.map(|all| &all[index]);
        for (range, target) in covered.iter().flat_map(|item| &item.targets) {
            literals.push((index, *range, target.clone()));
        }
        let named = comprehension_trojans((&module.tree, &module.name), &facts, &reexports);
        let named = named
            .into_iter()
            .map(|(name, at)| Site::plain(DYNAMIC, name, at));
        for site in sites(&module.tree, proof, binders, &reexports)
            .into_iter()
            .chain(named)
        {
            let exempt = covered.iter().flat_map(|item| &item.exempt);
            if exempt
                .into_iter()
                .any(|range| range.contains_range(site.range))
            {
                continue;
            }
            match site.kind {
                LITERAL => literals.push((index, site.range, site.detail)),
                _ => found.push((index, site)),
            }
        }
    }
    (literals, found)
}
