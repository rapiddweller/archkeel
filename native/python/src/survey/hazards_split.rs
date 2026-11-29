// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use std::collections::HashSet;

use super::binders::Binders;
use super::globals_read;
use super::hazards::{
    bindings, cleared, comprehension_trojans, proved, sites, table, Site, Split, BUILTINS, DYNAMIC,
    IMPORT_SYSTEM, LITERAL,
};
use super::hazards_names::{BUILTIN_TROJAN_HORSES, IMPORT_FUNCTIONS};
use super::lazy_cover::{Lazy, Load};
use super::literal;
use crate::module::Module;

#[path = "inert_texts.rs"]
mod inert_texts;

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
    let proved = proved(&items, &[&BUILTIN_TROJAN_HORSES, &IMPORT_FUNCTIONS]);
    let mut reads = globals_read::inert_reads(modules);
    for (found, texts) in reads.iter_mut().zip(inert_texts::ranges(modules, binders)) {
        found.extend(texts);
    }
    for (index, (module, binders)) in modules.iter().zip(binders).enumerate() {
        let facts = binders.proof_facts(&BUILTINS);
        let cleared = cleared(&module.tree, &items[index].2, &facts);
        let mut proof = literal::Proof::of(&module.tree, binders).without_replaced_loader(replaced);
        proof.prove_local(&module.tree, local_literals);
        let covered = lazy.map(|all| &all[index]);
        let start = literals.len();
        let named = comprehension_trojans((&module.tree, &module.name), &facts, &reexports);
        let named = named
            .into_iter()
            .map(|(name, at)| Site::plain(DYNAMIC, name, at));
        for site in sites(&module.tree, proof, binders, &reads[index], &reexports)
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
            let kind = (site.kind == DYNAMIC, site.kind == IMPORT_SYSTEM);
            if exempt
                .into_iter()
                .any(|range| range.contains_range(site.range))
                || HashSet::contains(&cleared, &site.range)
                || proved[index].covers(kind, &site.detail, site.range)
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
                literals.push((
                    index,
                    Load {
                        range: load.range,
                        target: load.target.clone(),
                        fixed: load.fixed && !replaced,
                    },
                ));
            }
        }
    }
    (literals, found)
}
