// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler-selected calls to the modules of a scan.

use crate::type_reach_facts::{Facts, SelectedFacts};
use std::collections::{BTreeMap, BTreeSet};

fn exact_module(scan: &str, compiler: &str) -> bool {
    scan.split_once('.')
        .is_some_and(|(_, name)| name.split('.').eq(compiler.split("::")))
}

/// The compiler-selected calls and matched scan modules of one configuration.
pub struct Reach {
    matched: usize,
    selected: Vec<SelectedFacts>,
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
        .chain(
            facts
                .selected()
                .filter_map(|s| s.operand.as_ref().map(|operand| &operand.module)),
        )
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
    pub(crate) fn selected(&self) -> impl Iterator<Item = &SelectedFacts> {
        self.selected.iter()
    }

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
        let selected = facts
            .selected()
            .filter_map(|s| {
                let from = owner.get(&s.from)?;
                let operand = s
                    .operand
                    .clone()
                    .filter(|_| exact_module(from, &s.from))
                    .and_then(|mut proof| {
                        let module = owner
                            .get(&proof.module)
                            .filter(|module| exact_module(module, &proof.module))?;
                        proof.module.clone_from(module);
                        Some(proof)
                    });
                Some(SelectedFacts {
                    from: from.clone(),
                    to: owner.get(&s.to)?.clone(),
                    imp: s
                        .imp
                        .split_once('\0')
                        .map_or(s.imp.as_str(), |(_, item)| item)
                        .to_owned(),
                    file: s.file.clone(),
                    impl_file: s.impl_file.clone(),
                    receiver_publication: s.receiver_publication.clone(),
                    line: s.line,
                    column: s.column,
                    operand,
                })
            })
            .filter(|s| s.from != s.to)
            .collect();
        Reach {
            matched: matched.len(),
            selected,
        }
    }

    /// How many scan modules have facts in this configuration.
    pub fn matched(&self) -> usize {
        self.matched
    }
}
