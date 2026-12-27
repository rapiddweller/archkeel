// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written declarations and imports that support alias and direct binding proofs.

use std::collections::{HashMap, HashSet};

use crate::module::builtin_roles::{self, Role};
use crate::module::Module;
use crate::survey::{
    binders::Binders,
    class_writes::ClassWrites,
    imports::{Collected, ModuleBinding},
};
use archkeel_facts::envelope::Target;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::vocab::AliasGap;
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::Expr;

use super::super::{
    found::{top_level, Found},
    Project,
};

pub(crate) struct Sym {
    pub(in crate::survey) plain_class: bool,
    pub(super) class: bool,
    pub(super) direct_function: Option<FactId>,
    reexport: bool,
}

/// The dotted text of a name or an attribute path.
pub(in crate::survey::declared) fn qualified_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(attr) => {
            let mut prefix = qualified_name(&attr.value)?;
            prefix.push('.');
            prefix.push_str(attr.attr.as_str());
            Some(prefix)
        }
        _ => None,
    }
}

type Imports = HashMap<String, HashMap<String, Imported>>;
type Bindings = HashMap<String, HashMap<String, ModuleBinding>>;

#[derive(Clone)]
pub(super) struct Imported {
    pub(super) target: String,
    pub(super) direct: Option<FactId>,
    reexport: Option<ModuleBinding>,
}

fn resolve_reexports(imports: &mut Imports, bindings: &Bindings) {
    let snapshot = imports.clone();
    for import in imports.values_mut().flat_map(|map| map.values_mut()) {
        follow_reexport_chain(&snapshot, bindings, import);
    }
}

fn follow_reexport_chain(snapshot: &Imports, bindings: &Bindings, import: &mut Imported) {
    let mut visited = HashSet::new();
    for _ in 0..8 {
        if !visited.insert(import.target.clone()) {
            break;
        }
        let Some((module, name)) = import.target.rsplit_once('.') else {
            break;
        };
        // A terminal import can name a module or an external type without a scanned symbol.
        if let Some(binding) = bindings.get(module).and_then(|map| map.get(name)) {
            if let ModuleBinding::ExternalSymbol(target) = binding {
                import.target.clone_from(target);
            }
            import.direct = None;
            import.reexport = Some(binding.clone());
            break;
        }
        let Some(next) = snapshot.get(module).and_then(|m| m.get(name)) else {
            break;
        };
        import.target.clone_from(&next.target);
        import.direct = None;
    }
}

/// The symbols of every module by qualified name, and the plain imports that bring one.
pub(crate) struct Context<'a> {
    binders: HashMap<&'a str, &'a Binders>,
    pub symbols: HashMap<String, Sym>,
    /// For each importing module: the name that a plain import binds to the qualified name.
    pub(super) imports: Imports,
    module_bindings: Bindings,
    pub(super) process_runs: HashMap<String, HashMap<String, EvidenceId>>,
    classes: HashSet<String>,
}

impl<'a> Context<'a> {
    pub(in crate::survey) fn collect(
        (modules, binders): (&'a [Module], &'a [Binders]),
        (found, project): (&[Found<'_>], &Project),
        imports: &Collected,
        (targets, written): (&[Target], &HashSet<String>),
        writes: &ClassWrites,
    ) -> Self {
        let mut index = Self {
            binders: modules
                .iter()
                .map(|module| module.name.as_str())
                .zip(binders)
                .collect(),
            symbols: HashMap::new(),
            imports: HashMap::new(),
            module_bindings: HashMap::new(),
            process_runs: HashMap::new(),
            classes: HashSet::new(),
        };
        for record in found.iter().flat_map(|module| &module.records) {
            index.index_record(record, written, project, writes);
        }
        index.collect_imports(imports, (targets, written));
        resolve_reexports(&mut index.imports, &index.module_bindings);
        index
    }

    fn index_record(
        &mut self,
        record: &Record<SymbolFact>,
        written: &HashSet<String>,
        project: &Project,
        writes: &ClassWrites,
    ) {
        let fact = record.payload();
        if let SymbolFact::Class(class) = fact {
            self.classes.insert(class.qualified_name.clone());
        }
        let Some(name) = fact.fields().qualified_name.filter(|_| top_level(record)) else {
            return;
        };
        let class = matches!(fact, SymbolFact::Class(_));
        let direct_function = match fact {
            SymbolFact::Function(data)
                if data.source_binding_unique == Some(true)
                    && !written.contains(data.module.as_str()) =>
            {
                Some(record.fact_id().clone())
            }
            _ => None,
        };
        self.symbols.insert(
            name.to_owned(),
            Sym {
                plain_class: class && project.plain_class(name, writes),
                reexport: matches!(fact, SymbolFact::Alias(_)),
                class,
                direct_function,
            },
        );
    }

    fn collect_imports(
        &mut self,
        imports: &Collected,
        (targets, written): (&[Target], &HashSet<String>),
    ) {
        let by_import: HashMap<_, _> = targets
            .iter()
            .map(|target| (target.import_id(), target))
            .collect();
        for record in &imports.records {
            let data = record.payload().data();
            let Some(binding_name) = imports.sole_binding(record) else {
                continue;
            };
            let target = by_import.get(record.fact_id()).copied();
            if let Some(symbol) = data
                .symbol
                .as_ref()
                .filter(|_| !written.contains(data.target_module.as_str()))
            {
                let direct = (matches!(record.payload(), ImportFact::Import(_)) && data.module_level_import && data.symbols_known
                    && data.source_binding_unique == Some(true)
                    && matches!(target, Some(Target::Local { module, .. }) if module == &data.target_module))
                    .then(|| record.fact_id().clone());
                self.imports
                    .entry(data.source_module.as_str().to_owned())
                    .or_default()
                    .insert(
                        binding_name.clone(),
                        Imported {
                            target: format!("{}.{symbol}", data.target_module.as_str()),
                            direct,
                            reexport: None,
                        },
                    );
            }
            let Some(target) = target else {
                continue;
            };
            if matches!(target, Target::Local { module, .. } if written.contains(module.as_str())) {
                continue;
            }
            let Some(binding) = imports.module_binding(record, target) else {
                continue;
            };
            super::process_launch::remember(&mut self.process_runs, record, target);
            self.module_bindings
                .entry(data.source_module.as_str().to_owned())
                .or_default()
                .insert(binding_name.clone(), binding);
        }
    }

    /// The item outside the project that `path` names through its sole import. The import does not
    /// name the class of a value in that module, so it says nothing about a longer path.
    /// Upstream: <https://github.com/rapiddweller/archkeel/issues/3253>.
    pub(super) fn outside(&self, path: &str, module: &str) -> Option<String> {
        let (head, tail) = path
            .split_once('.')
            .map_or((path, None), |(head, tail)| (head, Some(tail)));
        match (self.module_bindings.get(module)?.get(head)?, tail) {
            (ModuleBinding::ExternalModule(owner), Some(tail)) if !tail.contains('.') => {
                Some(format!("{owner}.{tail}"))
            }
            (ModuleBinding::ExternalSymbol(target), None) => Some(target.clone()),
            _ => None,
        }
    }

    pub(in crate::survey) fn resolve(
        &self,
        name: &str,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Option<(String, &Sym)> {
        if hidden.contains(name) {
            return None;
        }
        // The import identifies the declaration even if the facade has its own alias record.
        if let Some(import) = self.imports.get(module).and_then(|map| map.get(name)) {
            return Some((import.target.clone(), self.symbols.get(&import.target)?));
        }
        let own = format!("{module}.{name}");
        self.symbols.get(&own).map(|symbol| (own, symbol))
    }

    pub(in crate::survey::declared) fn alias_operand(
        &self,
        name: &str,
        module: &str,
    ) -> Result<String, AliasGap> {
        let external = |target: String| {
            let any = crate::names::packages(&target)
                .chain([target.as_str()])
                .any(|name| matches!(name, "typing.Any" | "typing_extensions.Any"));
            if any {
                Err(AliasGap::Opaque)
            } else {
                Ok(target)
            }
        };
        let mut scope = module;
        let mut path = name;
        let mut missing = AliasGap::MissingName;
        loop {
            let (head, tail) = path
                .split_once('.')
                .map_or((path, None), |(head, tail)| (head, Some(tail)));
            let binding = self
                .module_bindings
                .get(scope)
                .and_then(|map| map.get(head))
                .or_else(|| self.imports.get(scope)?.get(head)?.reexport.as_ref());
            match (binding, tail) {
                (Some(ModuleBinding::LocalModule(owner)), Some(tail)) => {
                    missing = AliasGap::MissingMember;
                    let full = format!("{owner}.{tail}");
                    let (prefix, _) = crate::names::packages(&full)
                        .filter(|prefix| prefix.len() >= owner.len())
                        .filter_map(|prefix| self.binders.get_key_value(prefix))
                        .last()
                        .ok_or(AliasGap::MissingMember)?;
                    scope = prefix;
                    path = tail
                        .get(scope.len() - owner.len()..)
                        .ok_or(AliasGap::MissingMember)?;
                }
                (
                    Some(
                        ModuleBinding::ExternalModule(owner) | ModuleBinding::ExternalSymbol(owner),
                    ),
                    Some(tail),
                ) => {
                    return external(format!("{owner}.{tail}"));
                }
                (Some(ModuleBinding::ExternalSymbol(target)), None) => {
                    return external(target.clone())
                }
                (None, _) => break,
                _ => return Err(AliasGap::Opaque),
            }
        }
        let (head, tail) = path
            .split_once('.')
            .map_or((path, None), |(head, tail)| (head, Some(tail)));
        let Some((target, symbol)) = self.resolve(head, scope, &HashSet::new()) else {
            let builtin = builtin_roles::named(Role::VALUE_CALL).any(|builtin| builtin == name);
            return (builtin
                && self
                    .binders
                    .get(module)
                    .is_some_and(|binders| binders.builtin_visible(name)))
            .then(|| format!("builtins.{name}"))
            .ok_or(missing);
        };
        if symbol.reexport {
            return Err(missing);
        }
        if let Some(nested) = tail {
            let name = format!("{target}.{nested}");
            return (symbol.class && self.classes.contains(&name))
                .then_some(name)
                .ok_or(AliasGap::MissingMember);
        }
        Ok(target)
    }
}
