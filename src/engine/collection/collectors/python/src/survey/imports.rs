// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Import records keep the form, scope and guard of the import.

use std::collections::{HashMap, HashSet};

use archkeel_facts::{envelope::Target, ImportFact, Record};

use super::binders::Binders;
use super::bound::Bound;
use super::guard::Guard;
use super::literal::Proof;
use super::package_body::Lookup;
use crate::module::{EvidenceMap, Module};

#[path = "import_statements.rs"]
mod statements;
#[cfg(test)]
pub(super) use statements::Alias;
use statements::{attribute, Collector};
pub(super) use statements::{literal_records, Aliases};

/// A proven module or external symbol bound by one import.
#[derive(Clone, Debug)]
pub(super) enum ModuleBinding {
    LocalModule(String),
    ExternalModule(String),
    ExternalSymbol(String),
}

impl Collected {
    pub(super) fn sole_binding<'a>(&self, record: &'a Record<ImportFact>) -> Option<&'a String> {
        let data = record.payload().data();
        let id = record.fact_id().as_str();
        if !self.sole.contains(id) || self.ambiguous.contains(id) || data.under_type_checking {
            return None;
        }
        data.binding.as_ref()
    }

    pub(super) fn bound_module<'a>(&'a self, record: &'a Record<ImportFact>) -> Option<&'a str> {
        let mut modules = self.bound_modules(record);
        let module = modules.next()?;
        modules.next().is_none().then_some(module)
    }

    pub(super) fn module_binding(
        &self,
        record: &Record<ImportFact>,
        target: &Target,
    ) -> Option<ModuleBinding> {
        let data = record.payload().data();
        let path = data.target_module.as_str();
        match (&data.symbol, target) {
            (None, Target::Local { .. }) => Some(ModuleBinding::LocalModule(
                self.bound_module(record)?.to_owned(),
            )),
            (None, Target::Builtin { .. } | Target::External { .. }) => Some(
                ModuleBinding::ExternalModule(self.bound_module(record)?.to_owned()),
            ),
            (Some(symbol), Target::Builtin { .. } | Target::External { .. }) => {
                Some(ModuleBinding::ExternalSymbol(format!("{path}.{symbol}")))
            }
            (Some(_), Target::Local { .. }) | (_, Target::Unresolved { .. }) => None,
        }
    }
}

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
    /// The module object each proven loader call returns, by source range.
    pub loads: HashMap<ruff_text_size::TextRange, String>,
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
    /// Whole-module bindings and their possible targets, in record order.
    pub(super) fn whole_modules(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.records
            .iter()
            .filter_map(|record| {
                let ImportFact::Import(data) = record.payload() else {
                    return None;
                };
                let (Some(binding), None) = (data.binding.as_deref(), data.symbol.as_deref())
                else {
                    return None;
                };
                Some(
                    self.bound_modules(record)
                        .map(move |module| (data.source_module.as_str(), binding, module)),
                )
            })
            .flatten()
    }

    /// What a whole-module import binds. The dependency target can differ from the bound module.
    pub(super) fn bound_modules<'a>(
        &'a self,
        record: &'a Record<ImportFact>,
    ) -> impl Iterator<Item = &'a str> {
        let written = self.bound_modules.get(record.fact_id().as_str());
        written.into_iter().flatten().map(String::as_str).chain(
            written
                .is_none()
                .then(|| record.payload().data().target_module.as_str()),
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
                self.ambiguous.insert(record.fact_id().as_str().to_owned());
                record.import_mut().written_binding = Some(false);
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
                ambiguous: &mut self.ambiguous,
                submodule_parents: &mut self.submodule_parents,
            };
            let Some((written, uses)) = attributes else {
                collector.body(&module.tree.body, true, false);
                self.written.push(Written {
                    origins: collector.origins,
                    loads: HashMap::new(),
                    proof: Proof {
                        enabled: true,
                        ..Proof::default()
                    },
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

#[cfg(test)]
#[path = "../../tests/unit/survey/imports_tests.rs"]
mod tests;
