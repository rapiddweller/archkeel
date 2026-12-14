// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compose annotation evidence from resolved imports and proven definitions (AD-3987).

use super::*;

struct Scope<'a> {
    module: &'a Module,
    bound: &'a Bound,
    names: Names<'a>,
    deferred: bool,
}

pub(super) fn compose(
    mut seed: kind::Project,
    mut proof: Proof,
    ((modules, binders, bounds), written): Files<'_>,
    writes: &ClassWrites,
    targets: &[Target],
    mut imports: HashMap<&str, Vec<&Record<ImportFact>>>,
    sets: (&HashSet<String>, &HashSet<String>),
) -> (kind::Project, Proof) {
    let resolved: HashMap<_, _> = targets
        .iter()
        .filter_map(|target| match target {
            Target::Local {
                module,
                runtime_file: None,
                declaration_file: None,
                ..
            } => Some((target.import_id(), module.as_str())),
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
        if written.contains(&module.name) || bound.opaque {
            continue;
        }
        let scope = Scope {
            module,
            bound,
            names: shapes::module_names(module, binder, bound, &imports, sets),
            deferred: future_annotations(&module.tree),
        };
        scope.relative_routes(&imports, &mut seed);
        let reader = Reader {
            names: &scope.names,
            proof: &proof,
            writes,
        };
        let guarded = scope.guarded(&reader, &imports, sets.1);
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
        for stmt in &scope.module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            if scope.bound.sole(node.name.as_str(), stmt.start())
                && !writes.can_replace_binding(node.name.as_str())
                && dataclass::proven(node, scope.deferred, &reader)
            {
                seed.plain_classes
                    .insert(format!("{}.{}", scope.module.name, node.name));
            }
        }
    }
    let project = kind::project(modules, binders, bounds, seed, |_, _| true);
    for scope in &scopes {
        for stmt in &scope.module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            let target = format!("{}.{}", scope.module.name, node.name);
            if project.plain_class(&target, writes)
                && !writes.can_replace_binding(node.name.as_str())
            {
                proof.leaves.insert(target);
            }
        }
    }
    // A round reads only the previous evidence. A cycle cannot seed itself.
    for _ in 0..kind::ROUNDS {
        let before = proof.leaves.len();
        let mut found = Vec::new();
        for scope in &scopes {
            let reader = Reader {
                names: &scope.names,
                proof: &proof,
                writes,
            };
            found.extend(reader.definitions(scope.module, scope.bound, scope.deferred));
        }
        proof.leaves.extend(found);
        if proof.leaves.len() == before {
            break;
        }
    }
    (project, proof)
}

impl Scope<'_> {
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
                || reader.writes.can_write(node.name.as_str())
                || !matches!(&*args.args,[base] if reader.form(base)==Some(Form::Enum))
                || !reader.class(node, false)
                || node.body.iter().any(|s| matches!(s, Stmt::FunctionDef(_)))
            {
                continue;
            }
            for name in node.body.iter().filter_map(member) {
                members.push(format!("{}.{}.{}", self.module.name, node.name, name.id));
            }
        }
        members
    }
}

fn member(stmt: &Stmt) -> Option<&ruff_python_ast::ExprName> {
    let Stmt::Assign(a) = stmt else { return None };
    let [Expr::Name(name)] = a.targets.as_slice() else {
        return None;
    };
    name.id.starts_with(char::is_alphabetic).then_some(name)
}

impl Reader<'_> {
    pub(in crate::survey::declared) fn field_default(
        &self,
        value: &Expr,
        hidden: &Hidden<'_>,
    ) -> bool {
        match value {
            Expr::Call(call)
                if call.arguments.args.is_empty() && call.arguments.keywords.is_empty() =>
            {
                matches!(self.names.eager_binding(&call.func,hidden), Binding::Builtin {target} if target=="frozenset" && !self.writes.can_write(&target))
            }
            Expr::Attribute(a) if !self.writes.can_write(a.attr.as_str()) => {
                let Binding::Imported { target } = self.names.eager_binding(&a.value, hidden)
                else {
                    return false;
                };
                self.proof.members.contains(&format!("{target}.{}", a.attr))
            }
            _ => false,
        }
    }
}
