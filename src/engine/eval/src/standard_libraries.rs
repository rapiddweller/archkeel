// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The standard library that a type binding of a component reads. It asks the same decision as
//! `Graph::library`: `Settings::standard` of the part that holds the module (#3055).

use std::collections::BTreeMap;

use archkeel_model::{Graph, Model, Settings};

/// The standard library that a type binding of a component reads (#3055): the one of each part
/// that holds a module of the component. A component without an observed module reads the
/// standard library of the one profile of the system; a system of several has none in common.
pub(crate) struct StandardLibraries<'m> {
    /// For each component, the settings of the part of one owned module of each profile; `None`
    /// for a module of no part, which no standard library covers.
    owned: BTreeMap<&'m str, Vec<Option<&'m Settings>>>,
    common: Option<&'m Settings>,
}

impl<'m> StandardLibraries<'m> {
    /// The owners include the claims by directory, which the contract alone does not list.
    pub(crate) fn of(model: &'m Model, graph: &'m Graph) -> Self {
        let mut owned: BTreeMap<&str, Vec<(&str, Option<&Settings>)>> = BTreeMap::new();
        for (name, owner) in model.module_owners() {
            let Some(component) = model.component_by_id(owner) else {
                continue;
            };
            let modules = owned.entry(component.id().as_text()).or_default();
            if !modules
                .iter()
                .any(|(seen, _)| graph.profile_of(seen) == graph.profile_of(name))
            {
                modules.push((name, graph.evidence_of(name).map(|part| part.settings())));
            }
        }
        let owned = owned
            .into_iter()
            .map(|(component, modules)| {
                (
                    component,
                    modules.into_iter().map(|(_, part)| part).collect(),
                )
            })
            .collect();
        Self {
            owned,
            common: (!graph.is_mixed()).then(|| graph.settings()),
        }
    }

    /// The standard library of one part, for a component of no observed module.
    #[cfg(test)]
    pub(crate) fn single(settings: &'m Settings) -> Self {
        Self {
            owned: BTreeMap::new(),
            common: Some(settings),
        }
    }

    /// True when `root` is standard for the language of `component`.
    pub(crate) fn holds(&self, component: &str, root: &str) -> bool {
        match self.owned.get(component) {
            Some(parts) => parts
                .iter()
                .all(|part| part.is_some_and(|settings| settings.standard(root))),
            None => self.common.is_some_and(|settings| settings.standard(root)),
        }
    }
}
