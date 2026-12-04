// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use super::binders::Binders;
use super::bound::Bound;
use super::hazards::{comprehension_trojans, reflect, sites_with_bindings, table, Site, LITERAL};
use super::imports::Written;
use super::literal::Load;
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
    let mut imports = super::imports::collect_for_hazard_tests((modules, binders, &bounds));
    split(
        (modules, binders, &bounds),
        &mut imports,
        &Default::default(),
    )
}

/// Keep each open site even when a table names a possible target of the call.
pub(super) fn split(
    (modules, binders, bounds): (&[Module], &[Binders], &[Bound]),
    imports: &mut [Written],
    shadows: &super::outside::RootShadows,
) -> Split {
    let (mut literals, mut found) = (Vec::new(), Vec::new());
    for (module, import) in modules.iter().zip(imports.iter_mut()) {
        reflect::aliases(&module.tree, &mut import.origins);
    }
    let reexports = table(imports.iter().map(|import| &import.origins));
    let each = modules.iter().zip(binders).zip(bounds).zip(imports);
    for (index, (((module, binders), body), import)) in each.enumerate() {
        let mut proof = import.proof.clone();
        proof.shadowed_importlib = shadows.shadows(super::literal::Loader::ImportModule.module());
        proof.shadowed_builtins = shadows.shadows(super::literal::Loader::DunderImport.module());
        let bound = &import.origins;
        let named = comprehension_trojans((&module.tree, &module.name), binders, &reexports, bound);
        for site in sites_with_bindings(&module.tree, proof, &reexports, (bound, body))
            .into_iter()
            .chain(named)
        {
            if site.kind == LITERAL {
                literals.push((
                    index,
                    Load {
                        scope: site.scope.item().to_owned(),
                        range: site.range,
                        target: site.detail,
                        fixed: true,
                    },
                ));
                continue;
            }
            found.push((index, site));
        }
    }
    (literals, found)
}
