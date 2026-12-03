// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use std::collections::HashSet;

use super::binders::Binders;
use super::bound::Bound;
use super::hazards::{
    bindings, comprehension_trojans, sites_with_bindings, table, Site, BUILTINS, LITERAL,
};
use super::literal::{Load, Loader, Proof};
use crate::module::Module;

#[cfg(test)]
#[path = "inert_texts_tests.rs"]
mod inert_texts_tests;

type Split = (Vec<(usize, Load)>, Vec<(usize, Site)>);

#[cfg(test)]
pub(super) fn split_for_tests(modules: &[Module], binders: &[Binders]) -> Split {
    let bounds: Vec<_> = modules
        .iter()
        .map(|module| Bound::of(&module.tree.body))
        .collect();
    split(modules, (binders, &bounds), (&[], &[]))
}

/// Keep each open site even when a table names a possible target of the call.
pub(super) fn split(
    modules: &[Module],
    (binders, bounds): (&[Binders], &[Bound]),
    (lazy, replaced): (&[Vec<Load>], &[Loader]),
) -> Split {
    let (mut literals, mut found) = (Vec::new(), Vec::new());
    let bindings: Vec<_> = modules
        .iter()
        .map(|module| {
            let package = if module.is_init() {
                module.name.as_str()
            } else {
                module
                    .name
                    .rsplit_once('.')
                    .map_or("", |(package, _)| package)
            };
            bindings(&module.tree, package)
        })
        .collect();
    let reexports = table(bindings.iter());
    for (index, ((module, binders), body)) in modules.iter().zip(binders).zip(bounds).enumerate() {
        let facts = binders.proof_facts(&BUILTINS);
        let proof = Proof::of(&module.tree, binders).without_replacements(replaced);
        let start = literals.len();
        let bound = &bindings[index];
        let named = comprehension_trojans((&module.tree, &module.name), &facts, &reexports, bound);
        for site in sites_with_bindings(&module.tree, proof, &reexports, (bound, body))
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
            found.push((index, site));
        }
        let direct: HashSet<_> = literals[start..]
            .iter()
            .map(|(_, load)| load.range)
            .collect();
        for load in lazy.get(index).into_iter().flatten() {
            if !direct.contains(&load.range) {
                literals.push((index, load.clone()));
            }
        }
    }
    (literals, found)
}
