// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind declared console commands to the exact source records of this survey.

use std::collections::HashMap;
use std::path::Path;

use archkeel_facts::data::entry_points::EntryEvidence;
use archkeel_facts::{Record, SymbolFact};
use archkeel_source::SourceTree;
use ruff_python_ast::Stmt;

use crate::inputs::PYPROJECT;
use crate::module::Module;
use crate::names::importable_path;
use crate::requirement::{source_tree_scripts, ScriptTable};

#[derive(Default)]
pub(super) struct Bindings {
    targets: HashMap<String, HashMap<String, Vec<EntryEvidence>>>,
    definitions: HashMap<String, Vec<EntryEvidence>>,
}

impl Bindings {
    pub(super) fn read(source_tree: &mut SourceTree, manifest: Option<&str>) -> Self {
        let mut bindings = Self::default();
        let Some(manifest) = manifest.filter(|path| Path::new(path).ends_with(PYPROJECT)) else {
            return bindings;
        };
        let Ok(scripts) = source_tree_scripts(source_tree, manifest) else {
            return bindings;
        };
        for script in scripts {
            if script.table != ScriptTable::Console || script.name.trim().is_empty() {
                continue;
            }
            let Some((module, name)) = script.target.split_once(':') else {
                continue;
            };
            bindings
                .targets
                .entry(module.to_owned())
                .or_default()
                .entry(name.to_owned())
                .or_default()
                .push(EntryEvidence {
                    path: manifest.to_owned(),
                    key: Some(format!("project.scripts.{}", script.name)),
                });
        }
        bindings
    }

    pub(super) fn bind(&mut self, module: &Module, stable: &[String]) {
        let Some(mut names) = self.targets.remove(&module.name) else {
            return;
        };
        if !importable_path(&module.rel, &module.name) {
            return;
        }
        for statement in &module.tree.body {
            let Stmt::FunctionDef(node) = statement else {
                continue;
            };
            let Some(entries) = names.remove(node.name.as_str()) else {
                continue;
            };
            if node.decorator_list.is_empty()
                && stable
                    .binary_search_by(|name| name.as_str().cmp(node.name.as_str()))
                    .is_ok()
            {
                self.definitions.insert(module.evidence_id(node), entries);
            }
        }
    }

    pub(super) fn attach(mut self, records: &mut [Record<SymbolFact>]) {
        if self.definitions.is_empty() {
            return;
        }
        for record in records {
            let [site] = record.evidence_ids.as_slice() else {
                continue;
            };
            let Some(entries) = self.definitions.remove(site.as_str()) else {
                continue;
            };
            if let Some(data) = record.callable_mut() {
                data.console_scripts = entries;
            }
        }
    }
}
