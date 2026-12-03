// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Import records keep the form, scope and guard of the import.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::ImportData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Stmt, StmtImportFrom};
use ruff_text_size::Ranged;

use super::binders::{first_part, Binders};
use super::bound::Bound;
use super::guard::Guard;
use super::literal::{Load, LoaderImports, Proof};
use super::package_body::{anchor, Lookup};
use crate::module::{EvidenceMap, Location, Module};
use crate::names::package_for;

#[path = "import_statements.rs"]
mod statements;
use statements::{import_target, owning_package};

/// What a module-level import binds a name to (`source.AliasBinding`): the target module, or
/// the module and the symbol joined by a dot.
pub(super) struct Alias {
    pub target: String,
    pub module: bool,
}

/// `ParsedModule.aliases`: the last module-level import of each name wins, as in the dict.
pub(super) type Aliases = HashMap<String, Alias>;

/// The import records of all modules, sorted by id, and the aliases of each module.
/// `binders` has one entry for each module.
#[cfg(test)]
pub(super) fn collect(
    modules: &[Module],
    binders: &[Binders],
    namespace: &str,
    evidence: &mut EvidenceMap,
) -> (Vec<Record<ImportFact>>, Vec<Aliases>) {
    let bounds: Vec<_> = modules
        .iter()
        .map(|module| Bound::of(&module.tree.body))
        .collect();
    let found = collect_all(
        (modules, binders, &bounds),
        &Lookup::of(modules, &bounds, super::module_uses::module_names(modules)),
        namespace,
        evidence,
    );
    (found.records, found.aliases)
}

/// What the import walk finds: the records, the aliases and the ambiguous records.
#[derive(Default)]
pub(super) struct Collected {
    pub records: Vec<Record<ImportFact>>,
    pub aliases: Vec<Aliases>,
    pub written: Vec<Written>,
    pub guards: Vec<Guard>,
    bound_modules: HashMap<String, HashSet<String>>,
    /// The ids of each `from pkg import name` where `pkg` can give an attribute or the module
    /// `pkg.name` (AD-450): the package binds the name, or has `__getattr__` or a star import.
    pub ambiguous: HashSet<String>,
    /// The ids of each import that is the one plain statement binding its name in its module
    /// (`bound.rs`): the only kind of import that can re-export a name (AD-504).
    pub sole: HashSet<String>,
    submodule_parents: Vec<(usize, String)>,
}

/// The written origins before package resolution and the loader bindings they prove.
pub(super) struct Written {
    pub origins: HashMap<String, Vec<String>>,
    pub proof: Proof,
}

/// Collect the written import statements of these files once.
pub(super) fn collect_all(
    input: (&[Module], &[Binders], &[Bound]),
    lookup: &Lookup<'_>,
    namespace: &str,
    evidence: &mut EvidenceMap,
) -> Collected {
    let (modules, binders, _) = input;
    let mut found = Collected {
        guards: modules
            .iter()
            .zip(binders)
            .map(|(module, binders)| Guard::of(&module.tree, binders))
            .collect(),
        ..Collected::default()
    };
    found.collect(input, lookup, namespace, evidence, None);
    found
}

#[cfg(test)]
pub(super) fn collect_for_hazard_tests(input: (&[Module], &[Binders], &[Bound])) -> Vec<Written> {
    collect_all(input, &Lookup::default(), "", &mut EvidenceMap::new()).written
}

impl Collected {
    /// What a whole-module import binds. The dependency target can differ from the bound module.
    pub(super) fn bound_modules<'a>(
        &'a self,
        record: &'a Record<ImportFact>,
    ) -> impl Iterator<Item = &'a str> {
        let written = self.bound_modules.get(record.id.as_str());
        written.into_iter().flatten().map(String::as_str).chain(
            written
                .is_none()
                .then(|| record.data.data().target_module.as_str()),
        )
    }

    /// Attach written attribute reads without walking the import statements again.
    pub(super) fn add_uses(
        &mut self,
        input: (&[Module], &[Binders], &[Bound]),
        lookup: &Lookup<'_>,
        namespace: &str,
        evidence: &mut EvidenceMap,
        written: &HashSet<String>,
        uses: &[Vec<super::module_uses::Use>],
    ) {
        for (index, parent) in std::mem::take(&mut self.submodule_parents) {
            if written.contains(&parent) {
                let record = &mut self.records[index];
                self.ambiguous.insert(record.id.as_str().to_owned());
                record.data.data_mut().written_binding = Some(false);
            }
        }
        self.collect(input, lookup, namespace, evidence, Some((written, uses)));
    }

    fn collect(
        &mut self,
        (modules, binders, bounds): (&[Module], &[Binders], &[Bound]),
        lookup: &Lookup<'_>,
        namespace: &str,
        evidence: &mut EvidenceMap,
        attributes: Option<(&HashSet<String>, &[Vec<super::module_uses::Use>])>,
    ) {
        let each = modules.iter().zip(binders).zip(bounds).zip(&self.guards);
        for (index, (((module, binders), bound), guard)) in each.enumerate() {
            let mut found = Aliases::new();
            let mut collector = Collector {
                module,
                binders,
                bound,
                sole: &mut self.sole,
                unique: binders.unique(),
                guard,
                lookup,
                namespace,
                evidence: &mut *evidence,
                records: &mut self.records,
                aliases: &mut found,
                bound_modules: &mut self.bound_modules,
                origins: HashMap::new(),
                loaders: LoaderImports::default(),
                ambiguous: &mut self.ambiguous,
                submodule_parents: &mut self.submodule_parents,
            };
            let Some((written, uses)) = attributes else {
                collector.body(&module.tree.body, true, false);
                self.written.push(Written {
                    origins: collector.origins,
                    proof: collector.loaders.proof(binders),
                });
                self.aliases.push(found);
                continue;
            };
            for found in &uses[index] {
                attribute(&mut collector, found, written);
            }
        }
    }
}

/// The import record of each proven import call (AD-472).
pub(super) fn literal_records(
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

struct Collector<'m, 'e> {
    module: &'m Module,
    binders: &'m Binders,
    bound: &'m Bound,
    sole: &'e mut HashSet<String>,
    unique: HashSet<String>,
    guard: &'m Guard,
    lookup: &'m Lookup<'m>,
    namespace: &'m str,
    evidence: &'e mut EvidenceMap,
    records: &'e mut Vec<Record<ImportFact>>,
    aliases: &'e mut Aliases,
    bound_modules: &'e mut HashMap<String, HashSet<String>>,
    origins: HashMap<String, Vec<String>>,
    loaders: LoaderImports,
    ambiguous: &'e mut HashSet<String>,
    submodule_parents: &'e mut Vec<(usize, String)>,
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
fn attribute(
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

#[cfg(test)]
#[path = "imports_tests.rs"]
mod tests;
