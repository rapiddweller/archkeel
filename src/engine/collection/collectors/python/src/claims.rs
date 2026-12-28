// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The checks of a Python import survey that only this collector knows (AD-450, AD-688). The core
//! runs them through `archkeel-runner` after admission has validated the reply with its
//! language-free minimum and the validation block, so they can only add rules: a builtin target
//! is a module of the standard library of the target, an external target is a package outside the
//! project and the standard library, and each import is an import statement or a literal import
//! call with known symbols, no specifier and no type flag.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::CallData;
use archkeel_facts::envelope::{Evidence, Facts, SourceCallCandidate, Target};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::{pinned_names, CallFact, FactData, ImportFact, Section, SymbolFact};

/// The producer accepted for a Python analyzer binding.
pub(crate) const PYREFLY_PRODUCER: &str = "pyrefly 1.5.3";

/// The claims of the survey that the model reads for a decision.
pub fn check(facts: &Facts) -> Result<(), String> {
    archkeel_facts::surveys::gaps_are_unknowns(facts)?;
    let project: HashSet<&str> = facts
        .files
        .iter()
        .map(|file| first_part(file.module.as_str()))
        .collect();
    let standard: HashSet<_> = pinned_names(&facts.validation.standard_library)
        .ok_or("the Python target has no standard library table")?
        .into_iter()
        .collect();
    for target in &facts.imports {
        match target {
            Target::Builtin { name, .. } => {
                let top = first_part(name);
                if project.contains(top) || !standard.contains(top) {
                    return Err(format!("a builtin target must be standard: {name}"));
                }
            }
            Target::External { package, .. } => {
                let name = package.as_str();
                let top = first_part(name);
                if top != name || project.contains(top) || standard.contains(top) {
                    return Err(format!("an external target must be a package: {name}"));
                }
            }
            Target::Local { .. } | Target::Unresolved { .. } => {}
        }
    }
    facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Imports(records) => Some(records),
            _ => None,
        })
        .flatten()
        .try_for_each(|record| statement(record.payload()))?;
    navigation(facts)
}

fn navigation(facts: &Facts) -> Result<(), String> {
    if facts.source_call_candidates.is_empty() {
        return Ok(());
    }
    let mut calls = HashMap::new();
    let mut symbols = HashMap::new();
    let mut imports = HashMap::new();
    for section in &facts.sections {
        match section {
            Section::Calls(rows) => {
                calls.extend(rows.iter().map(|row| (row.fact_id(), row.payload())))
            }
            Section::Symbols(rows) => {
                symbols.extend(rows.iter().map(|row| (row.fact_id(), row.payload())))
            }
            Section::Imports(rows) => imports.extend(rows.iter().map(|row| (row.fact_id(), row))),
            _ => {}
        }
    }
    let local: HashSet<_> = facts
        .imports
        .iter()
        .filter_map(|target| match target {
            Target::Local { import_id, .. } => Some(import_id),
            _ => None,
        })
        .collect();
    let evidence: HashMap<_, _> = facts.evidence.iter().map(|site| (&site.id, site)).collect();
    let constructors: HashMap<_, _> = facts
        .source_call_candidates
        .iter()
        .filter(|c| matches!(symbols.get(&c.declaration_id), Some(SymbolFact::Class(_))))
        .map(|c| (&c.call_id, &c.declaration_id))
        .collect();
    let written = WrittenBindings::new(
        symbols.values().copied(),
        imports.values().map(|row| row.payload()),
    );
    let index = Navigation {
        calls,
        symbols,
        imports,
        local,
        evidence,
        constructors,
        written,
    };
    match facts
        .source_call_candidates
        .iter()
        .find(|candidate| index.check(candidate).is_none())
    {
        None => Ok(()),
        Some(refused) => Err(index.refusal(refused)),
    }
}

struct Navigation<'a> {
    calls: HashMap<&'a FactId, &'a CallFact>,
    symbols: HashMap<&'a FactId, &'a SymbolFact>,
    imports: HashMap<&'a FactId, &'a archkeel_facts::Record<ImportFact>>,
    local: HashSet<&'a FactId>,
    evidence: HashMap<&'a EvidenceId, &'a Evidence>,
    constructors: HashMap<&'a FactId, &'a FactId>,
    written: WrittenBindings<'a>,
}

pub(crate) struct WrittenBindings<'a> {
    definitions: HashSet<&'a str>,
    /// The ends of the re-export routes that the survey proved, by the name that the module binds.
    routes: HashMap<String, Vec<&'a str>>,
}

impl<'a> WrittenBindings<'a> {
    pub(crate) fn new(
        symbols: impl Iterator<Item = &'a SymbolFact>,
        imports: impl Iterator<Item = &'a ImportFact>,
    ) -> Self {
        let definitions = symbols
            .filter(|symbol| {
                matches!(
                    symbol,
                    SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
                )
            })
            .filter_map(|symbol| symbol.fields().qualified_name)
            .collect();
        let mut routes: HashMap<_, Vec<_>> = HashMap::new();
        for import in imports.map(ImportFact::data) {
            let end = import
                .reexport_chain
                .as_ref()
                .and_then(|chain| chain.last());
            if let (Some(name), Some(end), true) =
                (&import.binding, end, import.module_level_import)
            {
                let bound = format!("{}.{name}", import.source_module.as_str());
                routes.entry(bound).or_default().push(end.as_str());
            }
        }
        Self {
            definitions,
            routes,
        }
    }

    /// The definition that FACTS prove for the written name must be the target: the name itself or
    /// the end of its re-export route. Without that proof, the analyzer states the definition.
    /// A member call cannot bind a sibling of a member that the owner declares with the written name.
    pub(crate) fn agrees(&self, call: &CallData, target: &str) -> bool {
        let written = call.expression.rsplit_once('.');
        if let (Some((_, written)), Some((owner, name))) = (written, target.rsplit_once('.')) {
            if written != name
                && self
                    .definitions
                    .contains(format!("{owner}.{written}").as_str())
            {
                return false;
            }
        }
        let mut proven = call
            .targets
            .iter()
            .map(String::as_str)
            .flat_map(|name| {
                let route = self
                    .routes
                    .get(name)
                    .filter(|_| !self.definitions.contains(name));
                std::iter::once(name).chain(route.into_iter().flatten().copied())
            })
            .filter(|name| self.definitions.contains(name))
            .peekable();
        proven.peek().is_none() || proven.any(|name| name == target)
    }
}

impl Navigation<'_> {
    fn provider<'a>(&'a self, candidate: &'a SourceCallCandidate) -> Option<&'a str> {
        let NavigationBinding::StarExport { export_id, .. } = &candidate.binding else {
            return Some(&candidate.target_module);
        };
        let ImportFact::Import(star) = self.imports.get(export_id)?.payload() else {
            return None;
        };
        (self.local.contains(export_id)
            && star.module_level_import
            && !star.under_type_checking
            && star.target_module.as_str() == candidate.target_module
            && star.symbol.as_deref() == Some("*")
            && star.binding.as_deref() == Some("*"))
        .then(|| star.source_module.as_str())
    }

    /// The place and the names of a refused binding, so that a user can find the call.
    fn refusal(&self, candidate: &SourceCallCandidate) -> String {
        let place = self
            .evidence
            .get(&candidate.call_evidence)
            .map_or_else(String::new, |site| format!("{}:{}: ", site.file, site.line));
        let (call, target) = (&candidate.expression, &candidate.target);
        format!("invalid source navigation binding: {place}`{call}` to `{target}`")
    }

    fn check(&self, candidate: &SourceCallCandidate) -> Option<()> {
        let CallFact::Calls(call) = self.calls.get(&candidate.call_id)? else {
            return None;
        };
        let target = self.symbols.get(&candidate.declaration_id)?;
        let source_module = candidate.source_module.as_str();
        let target_module = candidate.target_module.as_str();
        let valid = match &candidate.binding {
            NavigationBinding::Constructed {
                constructor_id,
                class_id,
            } => {
                let CallFact::Calls(ctor) = self.calls.get(constructor_id)? else {
                    return None;
                };
                let (SymbolFact::Class(class), SymbolFact::Method(method)) =
                    (self.symbols.get(class_id)?, target)
                else {
                    return None;
                };
                let owner = method.lexical_parent_id.as_ref()?;
                let SymbolFact::Class(parent) = self.symbols.get(owner)? else {
                    return None;
                };
                let inherited = class.module == parent.module
                    && matches!(class.base_declarations.as_slice(), [base] if base.targets == [parent.qualified_name.as_str()]);
                self.constructors.get(constructor_id) == Some(&class_id)
                    && matches!(ctor.source_definition_id, Nullable::Value(_))
                    && ctor.source_definition_id == call.source_definition_id
                    && (owner == class_id || inherited)
                    && candidate
                        .expression
                        .rsplit_once('.')
                        .is_some_and(|(_, name)| name == method.name)
            }
            NavigationBinding::Module => {
                source_module == target_module
                    && call.targets.contains(&candidate.target)
                    && !matches!(target, SymbolFact::Method(_))
            }
            NavigationBinding::Import { import_id }
            | NavigationBinding::StarExport { import_id, .. } => {
                let row = self.imports.get(import_id)?;
                let ImportFact::Import(import) = row.payload() else {
                    return None;
                };
                let provider = self.provider(candidate)?;
                let bound_site = row
                    .evidence_ids
                    .first()
                    .and_then(|id| self.evidence.get(id));
                let call_site = self.evidence.get(&candidate.call_evidence);
                let same_site = matches!((bound_site, call_site), (Some(bound), Some(call))
                if bound.file == call.file && bound.line == call.line && bound.column == call.column);
                self.local.contains(import_id)
                    && !import.under_type_checking
                    && import.source_module.as_str() == source_module
                    && import.target_module.as_str() == provider
                    && import.symbol.as_deref() == candidate.target.rsplit('.').next()
                    && import.binding.as_deref().map_or(same_site, |name| {
                        import.module_level_import && name == candidate.expression
                    })
                    && !matches!(target, SymbolFact::Method(_))
            }
            // These bindings belong to other language collectors.
            NavigationBinding::Receiver { .. } | NavigationBinding::WrittenName { .. } => false,
            NavigationBinding::Analyzer { producer } => {
                candidate.trust == NavigationTrust::Linked
                    && producer == PYREFLY_PRODUCER
                    && self.evidence.contains_key(&candidate.call_evidence)
                    && self.evidence.contains_key(&candidate.declaration_evidence)
                    && self.written.agrees(call, &candidate.target)
                    && matches!(
                        target,
                        SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
                    )
            }
        };
        valid.then_some(())
    }
}

/// A Python import is an import statement, or a literal import call (AD-536), with known symbols,
/// no specifier and no type flag. A whole-module import statement whose module object escapes has
/// names that the collector does not read (AD-708).
fn statement(fact: &ImportFact) -> Result<(), String> {
    let (ImportFact::Import(data) | ImportFact::DynamicImport(data)) = fact else {
        return Err("a Python import must be an import statement".to_owned());
    };
    let bare = data.specifier.is_none() && data.type_only.is_none();
    let module_object =
        matches!(fact, ImportFact::Import(_)) && data.symbol.is_none() && data.binding.is_some();
    if bare && (data.symbols_known || module_object) {
        return Ok(());
    }
    Err("a Python import has no specifier and no type flag".to_owned())
}

/// The first segment of a dotted name.
fn first_part(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

#[cfg(test)]
#[path = "../tests/unit/claims_tests.rs"]
mod tests;
