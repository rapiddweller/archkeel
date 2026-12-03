// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect written imports, their bindings, and their scope and guard.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::ImportData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Alias as AstAlias, Stmt, StmtImportFrom};
use ruff_text_size::Ranged;

use super::super::binders::{first_part, Binders};
use super::super::bound::Bound;
use super::super::guard::Guard;
use super::super::literal::{Load, LoaderImports};
use super::super::package_body::{anchor, Lookup};
use crate::module::{EvidenceMap, Location, Module};
use crate::names::package_for;

/// What a module-level import binds a name to (`source.AliasBinding`): the target module, or
/// the module and the symbol joined by a dot.
pub(in crate::survey) struct Alias {
    pub target: String,
    pub module: bool,
}

/// `ParsedModule.aliases`: the last module-level import of each name wins, as in the dict.
pub(in crate::survey) type Aliases = HashMap<String, Alias>;

/// The import record of each proven import call (AD-472).
pub(in crate::survey) fn literal_records(
    modules: &[Module],
    binders: &[Binders],
    namespace: &str,
    evidence: &mut EvidenceMap,
    sites: &[(usize, Load)],
) -> Vec<Record<ImportFact>> {
    let lookup = Lookup::default();
    let mut submodule_parents = Vec::new();
    let (mut records, mut aliases, mut ambiguous) = (Vec::new(), Aliases::new(), HashSet::new());
    let (bound, mut sole) = (Bound::default(), HashSet::new());
    let mut bound_modules = HashMap::new();
    let guard = Guard::default();
    for (index, load) in sites {
        let (module, binders) = (&modules[*index], &binders[*index]);
        let mut collector = Collector {
            module,
            binders,
            bound: &bound,
            sole: &mut sole,
            unique: HashSet::new(),
            guard: &guard,
            lookup: &lookup,
            namespace,
            evidence: &mut *evidence,
            records: &mut records,
            aliases: &mut aliases,
            bound_modules: &mut bound_modules,
            origins: HashMap::new(),
            loaders: LoaderImports::default(),
            ambiguous: &mut ambiguous,
            submodule_parents: &mut submodule_parents,
        };
        let found = Binding {
            target: &load.target,
            symbol: None,
            binding: None,
            bound_module: None,
            level: 0,
            attribute: false,
        };
        collector.record((&load.range, false, false), &found, load.fixed);
    }
    records
}

pub(super) struct Collector<'m, 'e> {
    pub(super) module: &'m Module,
    pub(super) binders: &'m Binders,
    pub(super) bound: &'m Bound,
    pub(super) sole: &'e mut HashSet<String>,
    pub(super) unique: HashSet<String>,
    pub(super) guard: &'m Guard,
    pub(super) lookup: &'m Lookup<'m>,
    pub(super) namespace: &'m str,
    pub(super) evidence: &'e mut EvidenceMap,
    pub(super) records: &'e mut Vec<Record<ImportFact>>,
    pub(super) aliases: &'e mut Aliases,
    pub(super) bound_modules: &'e mut HashMap<String, HashSet<String>>,
    pub(super) origins: HashMap<String, Vec<String>>,
    pub(super) loaders: LoaderImports,
    pub(super) ambiguous: &'e mut HashSet<String>,
    pub(super) submodule_parents: &'e mut Vec<(usize, String)>,
}

/// What one import binding is: the target, the symbol, the binding and the relative level.
struct Binding<'t> {
    target: &'t str,
    symbol: Option<&'t str>,
    binding: Option<&'t str>,
    bound_module: Option<&'t str>,
    level: u32,
    /// A use of a name through a module binding (`module_uses.rs`): an import that binds no name.
    attribute: bool,
}

impl Collector<'_, '_> {
    fn import(&mut self, statement: &Stmt, level: bool, guarded: bool) {
        let place = (statement, level, guarded);
        match statement {
            Stmt::Import(node) => {
                for alias in &node.names {
                    let name = alias.name.as_str();
                    let binding = alias
                        .asname
                        .as_ref()
                        .map_or(first_part(name), |a| a.as_str());
                    let origin = import_target(alias);
                    let found = Binding {
                        target: name,
                        symbol: None,
                        binding: Some(binding),
                        bound_module: Some(origin),
                        level: 0,
                        attribute: false,
                    };
                    self.note_origin(binding, origin.to_owned());
                    self.loaders.add(binding, name, None, 0);
                    self.bind(level, binding, origin.to_owned(), true);
                    self.record(place, &found, false);
                }
            }
            Stmt::ImportFrom(node) => self.import_from(node, place),
            _ => {}
        }
    }

    fn import_from(&mut self, node: &StmtImportFrom, place: (&Stmt, bool, bool)) {
        let written_anchor = anchor(node, owning_package(self.module));
        let anchor = written_anchor.clone().unwrap_or_else(|| {
            let module = node.module.as_ref().map_or("", |module| module.as_str());
            format!(
                "<unresolved:{}{module}:ImportError>",
                ".".repeat(node.level as usize)
            )
        });
        for alias in &node.names {
            let name = alias.name.as_str();
            let binding = alias.asname.as_ref().map_or(name, |a| a.as_str());
            if let Some(module) = &written_anchor {
                self.note_origin(binding, format!("{module}.{name}"));
                self.loaders.add(binding, module, Some(name), node.level);
            }
            if name == "*" {
                let found = Binding {
                    target: &anchor,
                    symbol: Some("*"),
                    binding: Some("*"),
                    bound_module: None,
                    level: node.level,
                    attribute: false,
                };
                self.record(place, &found, false);
                continue;
            }
            let (submodule, local, ambiguous) = self.lookup.resolve(&anchor, name);
            let target = if local {
                submodule.clone()
            } else {
                format!("{anchor}.{name}")
            };
            self.bind(place.1, binding, target, local);
            let found = Binding {
                target: if local { &submodule } else { &anchor },
                symbol: if local { None } else { Some(name) },
                binding: Some(binding),
                bound_module: None,
                level: node.level,
                attribute: false,
            };
            let index = self.records.len();
            self.record(place, &found, false);
            if self.records.len() == index {
                continue;
            }
            self.note_ambiguity(ambiguous);
            if local && !ambiguous {
                self.submodule_parents.push((index, anchor.clone()));
            }
        }
    }

    fn note_origin(&mut self, binding: &str, origin: String) {
        self.origins
            .entry(binding.to_owned())
            .or_default()
            .push(origin);
    }

    fn note_ambiguity(&mut self, ambiguous: bool) {
        if let Some(record) = self.records.last_mut().filter(|_| ambiguous) {
            self.ambiguous.insert(record.id.as_str().to_owned());
            record.data.data_mut().written_binding = Some(false);
        }
    }

    /// `_bind`: only a module-level import changes the namespace of the module.
    fn bind(&mut self, module_level: bool, binding: &str, target: String, module: bool) {
        if module_level {
            let alias = Alias { target, module };
            self.aliases.insert(binding.to_owned(), alias);
        }
    }

    fn record<N: Ranged>(
        &mut self,
        (node, module_level, guarded): (&N, bool, bool),
        b: &Binding,
        fixed_runtime_load: bool,
    ) {
        let module = self.module;
        let evidence_id = module.evidence(self.evidence, node);
        let Location { line, column, .. } = module.location(node);
        let in_scope = self.lookup.names.contains(b.target)
            || b.target == self.namespace
            || b.target
                .strip_prefix(self.namespace)
                .is_some_and(|rest| rest.starts_with('.'));
        let target_package = if in_scope {
            package_for(b.target)
        } else {
            first_part(b.target).to_owned()
        };
        let symbol = b.symbol.map_or(Part::Nothing, Part::Text);
        let parts = [
            Part::Text(&module.rel),
            Part::Number(line),
            Part::Number(column),
            Part::Text(b.target),
            symbol,
            b.binding.map_or(Part::Nothing, Part::Text),
        ];
        let init = module.is_init() && b.binding.is_some();
        let exported = b
            .binding
            .is_some_and(|name| self.binders.all_exports.contains(name));
        let literal_unique =
            self.binders.all_literal && b.binding.is_some_and(|name| self.unique.contains(name));
        let data = ImportData {
            source_module: ModuleName::new(module.name.as_str()),
            source_package: PackageName::new(module.package.as_str()),
            target_module: ModuleName::new(b.target),
            target_package: PackageName::new(target_package),
            symbol: b.symbol.map(str::to_owned),
            binding: b.binding.map(str::to_owned),
            symbols_known: true,
            specifier: None,
            type_only: None,
            relative_level: i64::from(b.level),
            under_type_checking: guarded,
            reexport: init || (exported && literal_unique),
            module_level_import: module_level,
            fixed_runtime_load,
            // AD-550: no other statement of the module binds the name, so `boundary_types` can
            // follow the import from this module to the definition.
            source_binding_unique: b.binding.map(|name| self.unique.contains(name)),
            ordinary_module: Some(!module.is_init()),
            reexport_candidate: Some(
                !init && module_level && exported && b.symbol.is_some() && !literal_unique,
            ),
            ..ImportData::statement()
        };
        let mut subjects: Vec<String> = [module.name.as_str(), b.target]
            .into_iter()
            .filter(|subject| !subject.is_empty())
            .map(str::to_owned)
            .collect();
        subjects.sort();
        let title = match b.symbol {
            Some(symbol) if !symbol.is_empty() => format!("Import {}.{symbol}", b.target),
            _ => format!("Import {}", b.target),
        };
        let id = stable_id("IMP", &parts);
        if let Some(module) = b.bound_module {
            self.bound_modules
                .entry(id.clone())
                .or_default()
                .insert(module.to_owned());
        }
        // `from m import A, A as A`: both aliases give this record of the statement once.
        let here = |made: &&Record<ImportFact>| made.evidence_ids[0].as_str() == evidence_id;
        let mut statement = self.records.iter().rev().take_while(here);
        if statement.any(|made| made.id.as_str() == id) {
            return;
        }
        let one = module_level
            && b.binding
                .is_some_and(|name| self.bound.sole(name, node.range().start()));
        if one {
            self.sole.insert(id.clone());
        }
        self.records.push(Record {
            id: FactId::new(id),
            evidence_class: EvidenceClass::Fact,
            area: Area::Dependencies,
            title,
            subjects,
            evidence_ids: vec![EvidenceId::new(evidence_id)],
            fact_ids: Vec::new(),
            // A literal import call binds no name: it is a call-form import (AD-536).
            data: if b.binding.is_some() || b.attribute {
                ImportFact::Import(data)
            } else {
                ImportFact::DynamicImport(data)
            },
        });
    }
}

/// A use of `name` through a module binding: the record of `from module import name`, with
/// no binding (#1415, AD-708).
pub(super) fn attribute(
    c: &mut Collector<'_, '_>,
    found: &crate::survey::module_uses::Use,
    written: &HashSet<String>,
) {
    let (submodule, local, ambiguous) = c.lookup.resolve(&found.module, &found.name);
    let binding = Binding {
        target: if local { &submodule } else { &found.module },
        symbol: if local { None } else { Some(&found.name) },
        binding: None,
        bound_module: None,
        level: 0,
        attribute: true,
    };
    c.record((&found.range, false, found.guarded), &binding, false);
    c.note_ambiguity(ambiguous || (local && written.contains(&found.module)));
}

/// The package that a relative import of the module starts from.
fn owning_package(module: &Module) -> &str {
    if module.is_init() {
        return &module.name;
    }
    module
        .name
        .rsplit_once('.')
        .map_or("", |(package, _)| package)
}

/// The module that `import a.b` binds: `a`, or `a.b` under an `as` name.
fn import_target(alias: &AstAlias) -> &str {
    let name = alias.name.as_str();
    if alias.asname.is_some() {
        name
    } else {
        first_part(name)
    }
}

impl Collector<'_, '_> {
    pub(super) fn body(&mut self, body: &[Stmt], module_level: bool, guarded: bool) {
        for statement in body {
            self.statement(statement, module_level, guarded);
        }
    }

    fn statement(&mut self, statement: &Stmt, level: bool, guarded: bool) {
        match statement {
            Stmt::Import(_) | Stmt::ImportFrom(_) => self.import(statement, level, guarded),
            Stmt::If(node) => {
                self.body(&node.body, level, guarded || self.guard.holds(&node.test));
                for clause in &node.elif_else_clauses {
                    let test = clause
                        .test
                        .as_ref()
                        .is_some_and(|test| self.guard.holds(test));
                    self.body(&clause.body, level, guarded || test);
                }
            }
            Stmt::FunctionDef(node) => self.body(&node.body, false, guarded),
            Stmt::ClassDef(node) => self.body(&node.body, false, guarded),
            Stmt::For(node) => {
                self.body(&node.body, level, guarded);
                self.body(&node.orelse, level, guarded);
            }
            Stmt::While(node) => {
                self.body(&node.body, level, guarded);
                self.body(&node.orelse, level, guarded);
            }
            Stmt::With(node) => self.body(&node.body, level, guarded),
            Stmt::Try(node) => {
                self.body(&node.body, level, guarded);
                for handler in &node.handlers {
                    let ruff_python_ast::ExceptHandler::ExceptHandler(handler) = handler;
                    self.body(&handler.body, level, guarded);
                }
                self.body(&node.orelse, level, guarded);
                self.body(&node.finalbody, level, guarded);
            }
            Stmt::Match(node) => {
                for case in &node.cases {
                    self.body(&case.body, level, guarded);
                }
            }
            _ => {}
        }
    }
}
