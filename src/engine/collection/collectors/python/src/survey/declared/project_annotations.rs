// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compose annotation evidence from resolved imports and proven definitions.

use super::kind;
use super::operands::{Form, Value};
use super::shape_names::Names;
use super::standard::{self, Proof, Reader};
use super::{dataclass, shapes};
use crate::module::Module;
use crate::survey::class_writes::{future_annotations, ClassWrites};
use crate::survey::imports::Collected;
use crate::survey::{binders::Binders, bound::Bound, hazards_split::RootShadows};
use archkeel_facts::envelope::Target;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::Stmt;
use ruff_text_size::Ranged;
use std::collections::{HashMap, HashSet};

type Files<'a> = (
    (&'a [Module], &'a [Binders], &'a [Bound]),
    &'a HashSet<String>,
);

pub(in crate::survey) fn annotations(
    minor: PyMinor,
    targets: &[Target],
    (shadows, writes, complete): (&RootShadows, &mut ClassWrites, bool),
    imports: &Collected,
    ((modules, binders, bounds), written): Files<'_>,
) -> (kind::Project, Proof) {
    let runtime = (10..=13).contains(&minor.number()).then_some(minor);
    let verify = |writes: &ClassWrites| {
        let by_module = shapes::imports_by_module(&imports.records);
        let (seed, proof) =
            standard::verify(runtime, targets, shadows, writes, modules, &by_module);
        (seed, proof, by_module)
    };
    if !complete || runtime.is_none() {
        let seed = if complete {
            verify(writes).0
        } else {
            kind::Project::default()
        };
        return (
            kind::project(modules, binders, bounds, seed, writes, |_, _| true),
            Proof::default(),
        );
    }
    let read = |writes: &ClassWrites| {
        let (seed, proof, by_module) = verify(writes);
        compose(
            seed,
            proof,
            ((modules, binders, bounds), written),
            writes,
            targets,
            by_module,
            imports,
        )
    };
    writes.check_applications(read, |(_, proof), name| proof.values.contains_key(name))
}

struct Scope<'a> {
    module: &'a Module,
    bound: &'a Bound,
    names: Names<'a>,
    deferred: bool,
}

// A completed module cannot establish a binding that an eager import needed
// while that module was still initializing. Advance only from available imports.
fn available<'a>(
    modules: &'a [Module],
    imports: &HashMap<&str, Vec<&Record<ImportFact>>>,
) -> HashSet<&'a str> {
    let local: HashSet<_> = modules.iter().map(|m| m.name.as_str()).collect();
    let mut dependencies = HashMap::<_, HashSet<_>>::new();
    for (&source, records) in imports {
        for record in records {
            let data = record.payload().data();
            if !data.module_level_import || data.under_type_checking {
                continue;
            }
            let target = data.target_module.as_str();
            // The import first runs each new package initializer. A package
            // that imports its own child is already being initialized.
            let parents = crate::names::packages(target).filter(|&parent| {
                parent != source
                    && !source
                        .strip_prefix(parent)
                        .is_some_and(|s| s.starts_with('.'))
            });
            dependencies
                .entry(source)
                .or_default()
                .extend(parents.chain([target]).filter(|name| local.contains(name)));
        }
    }
    let mut ready = HashSet::new();
    for _ in 0..kind::ROUNDS {
        let next: Vec<_> = local
            .difference(&ready)
            .copied()
            .filter(|name| {
                dependencies
                    .get(name)
                    .is_none_or(|deps| deps.is_subset(&ready))
            })
            .collect();
        if next.is_empty() {
            break;
        }
        ready.extend(next);
    }
    ready
}

fn compose(
    mut seed: kind::Project,
    mut proof: Proof,
    ((modules, binders, bounds), written): Files<'_>,
    writes: &ClassWrites,
    targets: &[Target],
    mut imports: HashMap<&str, Vec<&Record<ImportFact>>>,
    collected: &Collected,
) -> (kind::Project, Proof) {
    let ready = available(modules, &imports);
    let resolved: HashMap<_, _> = targets
        .iter()
        .filter_map(|target| match target {
            Target::Local {
                module,
                runtime_file: None,
                declaration_file: None,
                ..
            } if ready.contains(module.as_str()) => Some((target.import_id(), module.as_str())),
            Target::Builtin { name, .. } => Some((target.import_id(), name.as_str())),
            _ => None,
        })
        .collect();
    for records in imports.values_mut() {
        records.retain(|record| {
            let data = record.payload().data();
            let target = data.target_module.as_str();
            resolved.get(record.fact_id()) == Some(&target)
                && !written.contains(target)
                && data
                    .binding
                    .as_ref()
                    .is_some_and(|name| !writes.can_replace_binding(name))
                && data
                    .symbol
                    .as_ref()
                    .is_none_or(|name| !writes.can_replace_binding(name))
        });
    }
    let mut scopes = Vec::new();
    for ((module, binder), bound) in modules.iter().zip(binders).zip(bounds) {
        if !ready.contains(module.name.as_str()) || written.contains(&module.name) || bound.opaque {
            continue;
        }
        let scope = Scope {
            module,
            bound,
            names: shapes::module_names(module, binder, bound, &imports, collected),
            deferred: future_annotations(&module.tree),
        };
        scope.relative_routes(&imports, &mut seed);
        let reader = Reader {
            names: &scope.names,
            proof: &proof,
            writes,
        };
        let guarded = scope.guarded(&reader, &imports, &collected.ambiguous);
        proof.members.extend(scope.enum_members(&reader));
        if !guarded.is_empty() {
            proof.guarded.insert(module.name.clone(), guarded);
        }
        scopes.push(scope);
    }
    for scope in &scopes {
        let reader = Reader {
            names: &scope.names,
            proof: &proof,
            writes,
        };
        scope.standard_owners(&reader, &mut seed);
    }
    let project = kind::project(modules, binders, bounds, seed, writes, |_, m| {
        ready.contains(m.name.as_str())
    });
    for scope in &scopes {
        for stmt in &scope.module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            let target = format!("{}.{}", scope.module.name, node.name);
            if project.plain_class(&target, writes) && !writes.mutates(node.name.as_str()) {
                proof.values.insert(target, Value::Leaf);
            }
        }
    }
    // A round reads only the previous evidence. A cycle cannot seed itself.
    for _ in 0..kind::ROUNDS {
        let before = proof.values.len();
        let mut found = Vec::new();
        for scope in &scopes {
            let reader = Reader {
                names: &scope.names,
                proof: &proof,
                writes,
            };
            found.extend(reader.definitions(scope.module, scope.bound, scope.deferred));
        }
        proof.values.extend(found);
        if proof.values.len() == before {
            break;
        }
    }
    (project, proof)
}

impl Scope<'_> {
    fn standard_owners(&self, reader: &Reader<'_>, seed: &mut kind::Project) {
        for stmt in &self.module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            let name = node.name.as_str();
            if !self.bound.sole(name, stmt.start()) {
                continue;
            }
            let dataclass = dataclass::proven(node, self.deferred, reader);
            if reader.writes.written_owner(name)
                && (dataclass
                    || (node.decorator_list.is_empty()
                        && node.arguments.is_none()
                        && node.type_params.is_none()))
            {
                seed.written_owners
                    .insert(format!("{}.{name}", self.module.name));
            }
            if reader.writes.mutates(name) {
                continue;
            }
            if matches!(node.keywords(), [keyword]
                if keyword.arg.as_ref().is_some_and(|arg| arg.as_str() == "metaclass")
                    && reader.form(&keyword.value) == Some(Form::AbcMeta))
            {
                seed.abc_meta
                    .insert((self.module.name.clone(), stmt.start()));
            }
            if dataclass {
                seed.plain_classes
                    .insert(format!("{}.{name}", self.module.name));
            }
            if matches!(node.bases(), [base] if matches!(reader.form(base), Some(Form::Enum(_)))) {
                seed.enum_owners
                    .insert(format!("{}.{name}", self.module.name));
            }
        }
    }

    fn guarded(
        &self,
        reader: &Reader<'_>,
        imports: &HashMap<&str, Vec<&Record<ImportFact>>>,
        ambiguous: &HashSet<String>,
    ) -> HashMap<String, String> {
        let mut found = HashMap::new();
        let Some(records) = imports.get(self.module.name.as_str()) else {
            return found;
        };
        let direct = self
            .module
            .tree
            .body
            .iter()
            .flat_map(|stmt| match stmt {
                Stmt::If(node) if reader.form(&node.test) == Some(Form::Guard) => {
                    node.body.as_slice()
                }
                _ => &[],
            })
            .filter_map(|stmt| match stmt {
                Stmt::ImportFrom(node) => Some(node),
                _ => None,
            })
            .flat_map(|node| {
                node.names.iter().map(move |alias| {
                    (
                        alias.asname.as_ref().unwrap_or(&alias.name).as_str(),
                        node.start(),
                    )
                })
            })
            .collect::<HashMap<_, _>>();
        for record in records {
            let data = record.payload().data();
            let (Some(name), Some(symbol)) = (&data.binding, &data.symbol) else {
                continue;
            };
            if data.under_type_checking
                && data.module_level_import
                && !ambiguous.contains(record.fact_id().as_str())
                && direct
                    .get(name.as_str())
                    .is_some_and(|at| self.bound.only_at(name, *at))
            {
                found.insert(
                    name.clone(),
                    format!("{}.{symbol}", data.target_module.as_str()),
                );
            }
        }
        found
    }

    fn relative_routes(
        &self,
        imports: &HashMap<&str, Vec<&Record<ImportFact>>>,
        seed: &mut kind::Project,
    ) {
        let Some(records) = imports.get(self.module.name.as_str()) else {
            return;
        };
        let relative: HashSet<_> = records
            .iter()
            .filter_map(|record| {
                let data = record.payload().data();
                (data.relative_level > 0).then_some(data.binding.as_deref()?)
            })
            .collect();
        for (name, target) in self.names.imported_names() {
            if !relative.contains(name) {
                continue;
            }
            let Some((module, symbol)) = target.rsplit_once('.') else {
                continue;
            };
            seed.routes.insert(
                (self.module.name.clone(), name.to_owned()),
                (module.to_owned(), symbol.to_owned()),
            );
        }
    }

    fn enum_members(&self, reader: &Reader<'_>) -> Vec<String> {
        let mut members = Vec::new();
        for stmt in &self.module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            let Some(args) = &node.arguments else {
                continue;
            };
            if !self.bound.sole(node.name.as_str(), stmt.start())
                || reader.writes.mutates(node.name.as_str())
                || !matches!(&*args.args,[base] if matches!(reader.form(base), Some(Form::Enum(_))))
                || !reader.class(node, false)
                || node.body.iter().any(|s| matches!(s, Stmt::FunctionDef(_)))
            {
                continue;
            }
            for (name, _) in node.body.iter().filter_map(super::literals::enum_member) {
                members.push(format!("{}.{}.{name}", self.module.name, node.name));
            }
        }
        members
    }
}

impl Reader<'_> {
    fn definitions(&self, module: &Module, bound: &Bound, deferred: bool) -> Vec<(String, Value)> {
        let mut found = Vec::new();
        for (name, target) in self.names.imported_names() {
            if let Some(kind) = self
                .proof
                .value(target)
                .filter(|_| !self.writes.mutates(name))
            {
                found.push((format!("{}.{name}", module.name), kind));
            }
        }
        for stmt in &module.tree.body {
            let Some((name, kind)) = self.definition(stmt, deferred) else {
                continue;
            };
            if bound.sole(name, stmt.start()) && !self.writes.mutates(name) {
                found.push((format!("{}.{name}", module.name), kind));
            }
        }
        found
    }
}
