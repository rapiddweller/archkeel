// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use std::collections::HashSet;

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

/// Top-level names supplied by source roots.
#[derive(Default)]
pub(super) struct RootShadows(HashSet<String>);

impl RootShadows {
    pub(super) fn add_path(&mut self, roots: &HashSet<String>, rel: &str) {
        let source =
            str::strip_suffix(rel, "/__init__.py").or_else(|| str::strip_suffix(rel, ".py"));
        let native = || {
            let suffix = str::rsplit_once(rel, '.')?.1;
            matches!(suffix, "so" | "pyd").then_some(rel)
        };
        let Some(module) = source.or_else(native) else {
            return;
        };
        let (directory, name) = str::rsplit_once(module, '/').unwrap_or(("", module));
        if !str::is_empty(directory) && !roots.contains(directory) {
            return;
        }
        let name = str::split_once(name, '.').map_or(name, |(module, _)| module);
        self.0.insert(name.to_owned());
    }

    pub(super) fn shadows(&self, module: &str) -> bool {
        self.0.contains(module)
    }
}

/// Keep each open site even when a table names a possible target of the call.
pub(super) fn split(
    (modules, binders, bounds): (&[Module], &[Binders], &[Bound]),
    imports: &mut [Written],
    shadows: &RootShadows,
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

/// Keep the import open if another module can take the binding. The written import
/// records include resolved attribute reads. A spelling on an unrelated object is no use.
pub(super) fn local_binding(
    site: &Site,
    module: &Module,
    body: &Bound,
    records: &[archkeel_facts::Record<archkeel_facts::ImportFact>],
    targets: &[archkeel_facts::envelope::Target],
) -> bool {
    use super::hazards_names::{FILES, TRAVERSABLE, VERSION};
    use archkeel_facts::envelope::Target;
    let Some(local) = site.binding.as_deref() else {
        return false;
    };
    if !matches!(site.detail.as_str(), FILES | TRAVERSABLE | VERSION)
        || !body.sole(local, site.range.start())
    {
        return false;
    }
    let mut builtin = false;
    for (record, target) in records.iter().zip(targets) {
        let data = record.data.data();
        let symbol = data.symbol.as_deref();
        if data.target_module.as_str() == module.name
            && (!data.symbols_known || symbol == Some(local) || symbol == Some("*"))
        {
            return false;
        }
        if data.source_module.as_str() == module.name && data.binding.as_deref() == Some(local) {
            builtin =
                matches!(target, Target::Builtin { .. }) && data.symbols_known && symbol.is_some();
        }
    }
    builtin
}
