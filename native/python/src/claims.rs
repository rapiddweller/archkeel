// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The checks of a Python import survey that only this collector knows (AD-450, AD-688). The core
//! runs them through `archkeel-collect` after the store has validated the reply with its
//! language-free minimum and the validation block, so they can only add rules: a builtin target
//! is a module of the standard library of the target, an external target is a package outside the
//! project and the standard library, and each import is an import statement or a literal import
//! call with known symbols, no specifier and no type flag.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::CallData;
use archkeel_facts::envelope::{Evidence, Facts, SourceCallCandidate, Target};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::NavigationBinding;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::{CallFact, ImportFact, Section, SymbolFact};

/// The claims of the survey that the model reads for a decision.
pub fn check(facts: &Facts) -> Result<(), String> {
    archkeel_facts::surveys::gaps_are_unknowns(facts)?;
    let project: HashSet<&str> = facts
        .files
        .iter()
        .map(|file| first_part(file.module.as_str()))
        .collect();
    let standard = standard_library(&facts.validation.standard_library)
        .ok_or("the Python target has no standard library table")?;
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
        .try_for_each(|record| statement(&record.data))?;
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
            Section::Calls(rows) => calls.extend(rows.iter().map(|row| (&row.id, &row.data))),
            Section::Symbols(rows) => symbols.extend(rows.iter().map(|row| (&row.id, &row.data))),
            Section::Imports(rows) => imports.extend(rows.iter().map(|row| (&row.id, row))),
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
    for candidate in &facts.source_call_candidates {
        let valid = (|| {
            let CallFact::Calls(call) = calls.get(&candidate.call_id)? else {
                return None;
            };
            let target = symbols.get(&candidate.declaration_id)?;
            binding_matches(
                candidate, call, target, &symbols, &imports, &local, &evidence,
            )
            .then_some(())
        })()
        .is_some();
        if !valid {
            return Err("invalid source navigation binding".to_owned());
        }
    }
    Ok(())
}

fn binding_matches(
    candidate: &SourceCallCandidate,
    call: &CallData,
    target: &SymbolFact,
    symbols: &HashMap<&FactId, &SymbolFact>,
    imports: &HashMap<&FactId, &archkeel_facts::Record<ImportFact>>,
    local: &HashSet<&FactId>,
    evidence: &HashMap<&EvidenceId, &Evidence>,
) -> bool {
    let target_module = candidate.target_module.as_str();
    let source_module = candidate.source_module.as_str();
    match &candidate.binding {
        NavigationBinding::Module => {
            source_module == target_module
                && call.targets.contains(&candidate.target)
                && !matches!(target, SymbolFact::Method(_))
        }
        NavigationBinding::Import { import_id } => {
            let Some(row) = imports.get(import_id) else {
                return false;
            };
            let ImportFact::Import(import) = &row.data else {
                return false;
            };
            let bound_site = row.evidence_ids.first().and_then(|id| evidence.get(id));
            let call_site = evidence.get(&candidate.call_evidence);
            let same_site = matches!((bound_site, call_site), (Some(bound), Some(call))
                if bound.file == call.file && bound.line == call.line && bound.column == call.column);
            local.contains(import_id)
                && !import.under_type_checking
                && import.source_module.as_str() == source_module
                && import.target_module.as_str() == target_module
                && import.symbol.as_deref() == candidate.target.rsplit('.').next()
                && import.binding.as_deref().map_or(same_site, |name| {
                    import.module_level_import && name == candidate.expression
                })
                && !matches!(target, SymbolFact::Method(_))
        }
        NavigationBinding::Receiver { class_id } => {
            let (SymbolFact::Method(target), Nullable::Value(caller_id)) =
                (target, &call.source_definition_id)
            else {
                return false;
            };
            let Some(SymbolFact::Method(caller)) = symbols.get(caller_id) else {
                return false;
            };
            source_module == target_module
                && caller.lexical_parent_id.as_ref() == Some(class_id)
                && target.lexical_parent_id.as_ref() == Some(class_id)
                && candidate.expression.rsplit('.').next() == Some(target.name.as_str())
                && matches!(symbols.get(class_id), Some(SymbolFact::Class(_)))
        }
    }
}

/// The pinned list of the key of the reply (`archkeel-python-analyzer@3.12`), or none when the
/// key has no list.
fn standard_library(key: &str) -> Option<HashSet<&'static str>> {
    let names: HashSet<&'static str> = archkeel_facts::STANDARD_LIBRARY
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(owner, name)| (owner == key).then_some(name))
        .collect();
    (!names.is_empty()).then_some(names)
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
mod tests {
    use super::*;

    #[test]
    fn the_first_part_names_the_package() {
        assert_eq!(first_part("os.path"), "os");
        assert_eq!(first_part("app"), "app");
    }

    #[test]
    fn a_key_without_a_list_has_no_standard_library() {
        assert!(standard_library("archkeel-python-analyzer@3.12").is_some_and(|n| n.contains("os")));
        assert!(standard_library("archkeel-python-analyzer@3.10").is_none());
    }
}
