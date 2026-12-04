// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the integrity of the Rust producer's source claims without resolving source again.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{Evidence, Facts};
use archkeel_facts::ids::{EvidenceId, ModuleName};
use archkeel_facts::nested::DirectCall;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{MethodKind, Status};
use archkeel_facts::{CallFact, Section, SymbolFact};

type EvidenceIndex<'a> = HashMap<&'a EvidenceId, &'a Evidence>;
type Files<'a> = HashSet<(&'a ModuleName, &'a str)>;

/// Check the Rust producer's direct-call witnesses.
pub fn check(facts: &Facts) -> Result<(), String> {
    let evidence: EvidenceIndex<'_> = facts.evidence.iter().map(|site| (&site.id, site)).collect();
    let files: Files<'_> = facts
        .files
        .iter()
        .map(|file| (&file.module, file.rel_path.as_str()))
        .collect();
    direct_calls(
        facts,
        facts.direct_calls.as_deref().unwrap_or_default(),
        &evidence,
        &files,
    )
}

fn direct_calls(
    facts: &Facts,
    witnesses: &[DirectCall],
    evidence: &EvidenceIndex<'_>,
    files: &Files<'_>,
) -> Result<(), String> {
    if witnesses.is_empty() {
        return Ok(());
    }
    let mut calls = HashMap::new();
    let mut symbols = HashMap::new();
    for section in &facts.sections {
        match section {
            Section::Calls(rows) => calls.extend(rows.iter().map(|row| (&row.id, row))),
            Section::Symbols(rows) => symbols.extend(rows.iter().map(|row| (&row.id, row))),
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    let valid = witnesses.iter().all(|(site, target, binding)| {
        let Some(call) = calls.get(site) else {
            return false;
        };
        let Some(symbol) = symbols.get(target) else {
            return false;
        };
        let CallFact::Calls(data) = &call.data else {
            return false;
        };
        let (SymbolFact::Function(function) | SymbolFact::Method(function)) = &symbol.data else {
            return false;
        };
        let Nullable::Value(source_id) = &data.source_definition_id else {
            return false;
        };
        let Some(source) = symbols.get(source_id) else {
            return false;
        };
        let (SymbolFact::Function(source) | SymbolFact::Method(source)) = &source.data else {
            return false;
        };
        let method_matches = match &symbol.data {
            SymbolFact::Method(_) => {
                source.lexical_parent_id.is_some()
                    && source.lexical_parent_id == function.lexical_parent_id
                    && source.method_kind == Some(MethodKind::Instance)
                    && function.method_kind == Some(MethodKind::Instance)
                    && data.expression == function.name
            }
            _ => true,
        };
        seen.insert(site)
            && method_matches
            && binding.is_none()
            && source.module == data.source_module
            && source.qualified_name == data.source_scope
            && function.source_binding_unique == Some(true)
            && data.status == Status::Resolved
            && !data.candidates_truncated
            && data.targets.as_slice() == [function.qualified_name.as_str()]
            && data.target_evidence_ids.as_ref() == Some(&symbol.evidence_ids)
            && symbol.evidence_ids.iter().all(|id| {
                evidence
                    .get(id)
                    .is_some_and(|site| files.contains(&(&function.module, site.file.as_str())))
            })
            && !symbol.evidence_ids.is_empty()
    });
    valid
        .then_some(())
        .ok_or_else(|| "invalid direct-call witness".to_owned())
}
