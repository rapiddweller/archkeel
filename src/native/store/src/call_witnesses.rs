// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate direct-call references and the legacy import-bound witness format.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{DirectCall, Facts, Target};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, CommonData, ImportFact, IntoSection, Section, SymbolFact};

use crate::validate::Envelope;

type Index<'a, D> = HashMap<&'a FactId, &'a D>;

pub(crate) fn check(facts: &Facts, envelope: &Envelope<'_>) -> Result<(), String> {
    legacy_calls(facts)?;
    compiler_calls(facts)?;
    let mut written = facts
        .sections
        .iter()
        .filter_map(CallFact::records)
        .flatten()
        .filter_map(|row| {
            row.payload()
                .data()
                .written_target
                .as_ref()
                .map(|target| (row, target))
        })
        .peekable();
    if written.peek().is_none() {
        return Ok(());
    }
    let legacy: HashSet<_> = facts
        .direct_calls
        .iter()
        .flatten()
        .map(|link| &link.0)
        .collect();
    let symbols: HashSet<_> = facts
        .sections
        .iter()
        .filter_map(SymbolFact::records)
        .flatten()
        .map(|row| row.fact_id())
        .collect();
    let modules: HashSet<_> = facts.files.iter().map(|file| &file.module).collect();
    for (row, target) in written {
        if legacy.contains(row.fact_id())
            || !symbols.contains(&target.definition_id)
            || !modules.contains(&target.source_root)
            || !envelope
                .evidence
                .contains_key(target.expression_evidence_id.as_str())
            || !row.evidence_ids.contains(&target.expression_evidence_id)
        {
            return Err("invalid written call target reference".to_owned());
        }
    }
    Ok(())
}

fn compiler_calls(facts: &Facts) -> Result<(), String> {
    let mut links = facts
        .sections
        .iter()
        .filter_map(CallFact::records)
        .flatten()
        .filter_map(|row| {
            row.payload()
                .data()
                .compiler_target
                .as_ref()
                .map(|target| (row, target))
        })
        .peekable();
    if links.peek().is_none() {
        return Ok(());
    }
    let definitions: HashMap<_, _> = facts
        .sections
        .iter()
        .filter_map(SymbolFact::records)
        .flatten()
        .filter_map(|row| match row.payload() {
            SymbolFact::Function(data) | SymbolFact::Method(data) => Some((row.fact_id(), data)),
            _ => None,
        })
        .collect();
    let legacy: HashSet<_> = facts
        .direct_calls
        .iter()
        .flatten()
        .map(|link| &link.0)
        .collect();
    for (row, target) in links {
        let CallFact::Calls(call) = row.payload() else {
            return Err("compiler binding on a non-call".to_owned());
        };
        let Nullable::Value(caller) = &call.source_definition_id else {
            return Err("missing compiler caller".to_owned());
        };
        let (Some(source), Some(destination)) = (definitions.get(caller), definitions.get(target))
        else {
            return Err("unknown compiler call endpoint".to_owned());
        };
        if legacy.contains(row.fact_id())
            || call.written_target.is_some()
            || row.evidence_ids.is_empty()
            || !matches!(call.status, Status::Resolved | Status::PartiallyResolved)
            || call.candidates_truncated
            || call.candidate_count != 1
            || source.module != call.source_module
            || source.qualified_name != call.source_scope
            || call.targets.as_slice() != [destination.qualified_name.as_str()]
        {
            return Err("invalid compiler call binding".to_owned());
        }
    }
    Ok(())
}

fn legacy_calls(facts: &Facts) -> Result<(), String> {
    let Some(witnesses) = &facts.direct_calls else {
        return Ok(());
    };
    if Vec::is_empty(witnesses) {
        return Ok(());
    }
    let (mut calls, mut functions, mut imports) = (HashMap::new(), HashMap::new(), HashMap::new());
    for section in &facts.sections {
        match section {
            Section::Calls(rows) => {
                calls.extend(rows.iter().map(|row| (row.fact_id(), row.payload())))
            }
            Section::Symbols(rows) => {
                functions.extend(rows.iter().map(|row| (row.fact_id(), row.payload())))
            }
            Section::Imports(rows) => {
                imports.extend(rows.iter().map(|row| (row.fact_id(), row.payload())))
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    let local: HashMap<_, _> = facts
        .imports
        .iter()
        .filter_map(|target| match target {
            Target::Local {
                import_id, module, ..
            } => Some((import_id, module)),
            _ => None,
        })
        .collect();
    if witnesses.iter().all(|link| {
        seen.insert(&link.0) && call_link(link, (&calls, &functions, &imports, &local)).is_some()
    }) {
        Ok(())
    } else {
        Err("invalid direct-call witness".to_owned())
    }
}

fn call_link(
    (site, function, import): &DirectCall,
    (calls, symbols, imports, local): (
        &Index<CallFact>,
        &Index<SymbolFact>,
        &Index<ImportFact>,
        &Index<ModuleName>,
    ),
) -> Option<()> {
    let CallFact::Calls(call) = calls.get(site)? else {
        return None;
    };
    let SymbolFact::Function(target) = symbols.get(function)? else {
        return None;
    };
    let Nullable::Value(caller) = &call.source_definition_id else {
        return None;
    };
    let (SymbolFact::Function(source) | SymbolFact::Method(source)) = symbols.get(caller)? else {
        return None;
    };
    let valid = source.module == call.source_module
        && source.qualified_name == call.source_scope
        && target.source_binding_unique == Some(true)
        && Vec::is_empty(&target.decorators)
        && target.lexical_parent_id.is_none()
        && target.qualified_name == format!("{}.{}", target.module.as_str(), target.name)
        && call.status == Status::Resolved
        && !call.candidates_truncated
        && Vec::as_slice(&call.targets) == [target.qualified_name.as_str()];
    if !valid {
        return None;
    }
    let exact = match import {
        None => target.module == source.module && target.name == call.expression,
        Some(id) => {
            let ImportFact::Import(origin) = imports.get(id)? else {
                return None;
            };
            origin.source_module == source.module
                && origin.target_module == target.module
                && local.get(id) == Some(&&target.module)
                && origin.symbol.as_deref() == Some(target.name.as_str())
                && origin.binding.as_deref() == Some(call.expression.as_str())
                && origin.module_level_import
                && !origin.under_type_checking
                && origin.symbols_known
                && origin.source_binding_unique == Some(true)
        }
    };
    exact.then_some(())
}
