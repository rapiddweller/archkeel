// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compose annotation evidence from resolved imports and proven definitions.

use super::standard::{self, Form, Proof, Reader};
use super::{dataclass, shapes};
use crate::module::Module;
use crate::survey::class_writes::{future_annotations, ClassWrites};
use crate::survey::{binders::Binders, bound::Bound, hazards_split::RootShadows};
use archkeel_facts::envelope::Target;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::Stmt;
use ruff_text_size::Ranged;
use std::collections::HashSet;

type Files<'a> = (
    (&'a [Module], &'a [Binders], &'a [Bound]),
    &'a HashSet<String>,
);

pub(in crate::survey) fn annotations(
    minor: PyMinor,
    targets: &[Target],
    (shadows, writes, complete): (&RootShadows, &ClassWrites, bool),
    imports: &[Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
    ((modules, binders, bounds), written): Files<'_>,
) -> (HashSet<String>, Proof) {
    if !complete
        || !(10..=13).contains(&minor.number())
        || shadows.shadows("abc")
        || writes.can_replace_binding("abc")
    {
        return Default::default();
    }
    let by_module = shapes::imports_by_module(imports);
    let (mut bases, mut proof) =
        standard::verify(minor, targets, shadows, writes, modules, &by_module);
    if !dataclass::intact(modules, targets, writes, imports, sets) {
        proof.forms.retain(|_, form| *form != Form::Dataclass);
    }
    for ((module, binder), bound) in modules.iter().zip(binders).zip(bounds) {
        if written.contains(&module.name) {
            continue;
        }
        let names = shapes::module_names(module, binder, bound, &by_module, sets);
        let reader = Reader {
            names: &names,
            proof: &proof,
            writes,
        };
        let found = reader.definitions(module, bound, &mut bases);
        proof.leaves.extend(found);
    }
    (bases, proof)
}

impl Reader<'_> {
    fn definitions(
        &self,
        module: &Module,
        bound: &Bound,
        bases: &mut HashSet<String>,
    ) -> Vec<String> {
        let mut found = Vec::new();
        let deferred = future_annotations(&module.tree);
        for (name, target) in self.names.imported_names() {
            if matches!(
                self.proof.forms.get(target),
                Some(Form::Leaf | Form::Generic)
            ) && !self.writes.mutates(name)
            {
                found.push(format!("{}.{name}", module.name));
            }
        }
        for stmt in &module.tree.body {
            let name = match stmt {
                Stmt::ClassDef(node)
                    if bound.sole(node.name.as_str(), stmt.start())
                        && !self.writes.mutates(node.name.as_str())
                        && dataclass::proven(node, deferred, self) =>
                {
                    bases.insert(format!("{}.{}", module.name, node.name));
                    continue;
                }
                _ => self.definition(stmt, deferred),
            };
            let Some(name) = name else {
                continue;
            };
            if bound.sole(name, stmt.start()) && !self.writes.mutates(name) {
                found.push(format!("{}.{name}", module.name));
            }
        }
        found
    }
}
