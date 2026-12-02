// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler-selected calls to the modules of a scan.

use crate::type_reach_facts::Facts;
use std::collections::{BTreeMap, BTreeSet};

/// The compiler-selected calls and matched scan modules of one configuration.
pub struct Reach {
    matched: usize,
}

fn owners(
    facts: &Facts,
    ordinary: &BTreeSet<String>,
    exclude_tests: bool,
    binary_owner: impl Fn(&str, &str, Option<&str>) -> Result<String, Vec<String>>,
) -> BTreeMap<String, String> {
    let namespace = ordinary
        .iter()
        .next()
        .and_then(|name| name.split('.').next())
        .unwrap_or_default();
    let paths: BTreeSet<_> = facts
        .mods
        .iter()
        .chain(facts.binary_files.keys())
        .chain(facts.impls.iter().filter(|i| i.run).map(|i| &i.module))
        .chain(facts.fns.values().map(|(module, _)| module))
        .chain(facts.selected().flat_map(|s| [&s.from, &s.to]))
        .collect();
    let mut owner = BTreeMap::new();
    for path in paths {
        if let Some((root, module)) = path.split_once('\0') {
            let binding = facts.binary_files.get(path);
            let product = binding.and_then(|files| files.product.as_ref());
            let all = binding.map(|files| &files.all);
            let files = if exclude_tests { product.or(all) } else { all };
            let file = files
                .filter(|files| files.len() == 1)
                .and_then(|files| files.first())
                .map(String::as_str);
            if let Ok(name) = binary_owner(root, module, file) {
                owner.insert(path.clone(), name);
            }
            continue;
        }
        let full = format!("{namespace}.{}", path.replace("::", "."));
        let mut name = full.as_str();
        loop {
            if ordinary.contains(name) {
                owner.insert(path.clone(), name.to_owned());
                break;
            }
            let Some((parent, _)) = name.rsplit_once('.') else {
                break;
            };
            name = parent;
        }
    }
    owner
}

impl Reach {
    /// Bind one configuration's compiler facts to scan modules.
    pub fn new(
        facts: &Facts,
        ordinary: &BTreeSet<String>,
        exclude_tests: bool,
        binary_owner: impl Fn(&str, &str, Option<&str>) -> Result<String, Vec<String>>,
    ) -> Reach {
        let owner = owners(facts, ordinary, exclude_tests, binary_owner);
        let mut matched = BTreeSet::new();
        for module in facts
            .mods
            .iter()
            .filter(|m| !m.contains('\0') || facts.binary_bodies.contains(*m))
            .chain(facts.fns.values().map(|(module, _)| module))
            .chain(
                facts
                    .impls
                    .iter()
                    .filter(|imp| imp.run)
                    .map(|imp| &imp.module),
            )
        {
            if let Some(name) = owner.get(module) {
                matched.insert(name);
            }
        }
        Reach {
            matched: matched.len(),
        }
    }

    /// How many scan modules have facts in this configuration.
    pub fn matched(&self) -> usize {
        self.matched
    }
}
