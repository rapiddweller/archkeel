// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scanned namespaces that a written import or a fixed loader binding exposes (AD-2106).

use std::collections::{HashMap, HashSet};

use super::super::package_body::Lookup;
use super::proof::{Origin, Unproven};

/// The facts that the visitor reads about the scan.
pub(super) struct Scan<'m> {
    pub(super) lookup: &'m Lookup<'m>,
    /// The imports of each module by bound name.
    pub(super) imports: HashMap<(&'m str, &'m str), Vec<Origin<'m>>>,
    /// The classes whose own state the scan does not prove.
    pub(super) unproven: Unproven,
}

impl Scan<'_> {
    pub(super) fn contains(&self, module: &str) -> bool {
        let (names, directories) = self.lookup.scope_names();
        names.contains(module) || directories.contains(module)
    }

    /// A package can bind a different module before Python loads the child of the same name.
    pub(super) fn module_values(&self, origin: &Origin<'_>, targets: &mut Vec<String>) {
        let Some(symbol) = origin.symbol else {
            targets.push(origin.target.to_owned());
            return;
        };
        let mut current = (origin.target, symbol);
        let mut seen = HashSet::new();
        while seen.insert(current) {
            let (module, name) = current;
            let submodule = format!("{module}.{name}");
            if self.contains(&submodule) {
                targets.push(submodule);
            }
            let Some(origin) = self
                .imports
                .get(&current)
                .and_then(|origins| origins.iter().find(|origin| origin.sole))
            else {
                break;
            };
            if let Some(symbol) = origin.symbol {
                current = (origin.target, symbol);
                continue;
            }
            if self.contains(origin.target) {
                targets.push(origin.target.to_owned());
            }
            break;
        }
    }

    /// The module and each module below it.
    pub(super) fn below(&self, module: &str) -> Vec<String> {
        let child = format!("{module}.");
        let names = self.lookup.names.iter().copied();
        names
            .filter(|name| *name == module || name.starts_with(&child))
            .map(str::to_owned)
            .collect()
    }
}
