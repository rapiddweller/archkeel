// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites of all modules of a scan: proven imports and hazards, with the names that the
//! modules re-export to each other (AD-450, AD-1094).

use std::collections::HashSet;

use super::binders::Binders;
use super::bound::Bound;
use super::hazards::{
    comprehension_trojans, reflect, sites_with_bindings, table, Site, RESOURCE_ANCHOR,
};
use super::imports::Written;
use super::literal::{Load, Loader};
use crate::module::Module;

#[cfg(test)]
#[path = "../../tests/unit/survey/inert_texts_tests.rs"]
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

    pub(super) fn typing(&self) -> bool {
        self.shadows("typing") || self.shadows("typing_extensions")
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
        proof.shadowed_typing = shadows.typing();
        proof.shadowed_importlib = shadows.shadows(super::literal::Loader::ImportModule.module());
        proof.shadowed_builtins = shadows.shadows(super::literal::Loader::DunderImport.module());
        let bound = &import.origins;
        let named = comprehension_trojans((&module.tree, &module.name), binders, &reexports, bound);
        for site in sites_with_bindings(&module.tree, proof, &reexports, (bound, body))
            .into_iter()
            .chain(named)
        {
            if site.kind == RESOURCE_ANCHOR {
                // The anchor imports its package and returns a reader, not the module. It is no
                // loader of the closed set of AD-1770 (AD-2231).
                literals.push((
                    index,
                    Load {
                        scope: site.scope.item().to_owned(),
                        range: site.range,
                        target: site.detail,
                        fixed: false,
                        returned: None,
                    },
                ));
                continue;
            }
            if let Some(loader) = site.loader {
                // The proof admits only an empty fromlist, so __import__ returns the root.
                let returned = match loader {
                    Loader::ImportModule => &site.detail,
                    Loader::DunderImport => super::binders::first_part(&site.detail),
                };
                let returned = returned.to_owned();
                import.loads.insert(site.range, returned.clone());
                literals.push((
                    index,
                    Load {
                        scope: site.scope.item().to_owned(),
                        range: site.range,
                        target: site.detail,
                        fixed: true,
                        returned: Some(returned),
                    },
                ));
                continue;
            }
            found.push((index, site));
        }
    }
    (literals, found)
}

/// Keep only proven standard-library bindings that no other module can take.
/// Outside scripts have written imports but no resolved attribute records.
pub(super) fn local_bindings<'a>(
    records: &'a [archkeel_facts::Record<archkeel_facts::ImportFact>],
    targets: &[archkeel_facts::envelope::Target],
    outside: &'a [archkeel_facts::Record<archkeel_facts::ImportFact>],
) -> HashSet<(&'a str, &'a str)> {
    use archkeel_facts::envelope::Target;
    let mut local = HashSet::new();
    if records.len() != targets.len() {
        return local;
    }
    for (record, target) in records.iter().zip(targets) {
        let data = record.payload().data();
        if matches!(target, Target::Builtin { .. }) && data.symbols_known && data.symbol.is_some() {
            if let Some(binding) = data.binding.as_deref() {
                local.insert((data.source_module.as_str(), binding));
            }
        }
    }
    let mut exposed = HashSet::new();
    for record in records.iter().chain(outside) {
        let data = record.payload().data();
        let module = data.target_module.as_str();
        match data.symbol.as_deref() {
            Some(name) if data.symbols_known && name != "*" => {
                local.remove(&(module, name));
            }
            _ => {
                exposed.insert(module);
            }
        }
    }
    local.retain(|(module, _)| !exposed.contains(module));
    local
}

pub(super) fn local_binding(
    site: &Site,
    module: &Module,
    body: &Bound,
    local: &HashSet<(&str, &str)>,
) -> bool {
    use super::hazards_names::{FILES, FIND_SPEC, TRAVERSABLE, VERSION};
    matches!(
        site.detail.as_str(),
        FILES | FIND_SPEC | TRAVERSABLE | VERSION
    ) && site.binding.as_deref().is_some_and(|name| {
        body.sole(name, site.range.start()) && local.contains(&(module.name.as_str(), name))
    })
}
