// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Build the graph's inventory of direct calls from a trusted reply.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Facts;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::{CallFact, Section, SymbolFact};

/// A proved call site, module, lexical scope, target name and evidence.
pub type ExactCall = (FactId, String, String, String, Vec<EvidenceId>);

#[derive(Debug)]
pub(crate) struct CallInventory {
    pub(crate) calls: Vec<ExactCall>,
    pub(crate) written_calls: Vec<ExactCall>,
    pub(crate) targets: HashSet<String>,
    pub(crate) complete: HashSet<String>,
    pub(crate) bodies: HashMap<String, u64>,
    pub(crate) constructors: HashSet<FactId>,
    pub(crate) actuals: HashMap<FactId, Vec<archkeel_facts::envelope::WrittenActual>>,
    pub(crate) formals: HashMap<String, Vec<archkeel_facts::nested::Parameter>>,
}

pub(super) fn direct_calls(
    facts: &Facts,
    constructed: Option<&archkeel_store::CallOwners>,
) -> Option<CallInventory> {
    let live = facts.direct_calls.as_ref()?;
    let sites: HashSet<&FactId> = live.iter().map(|(site, _, _, _)| site).collect();
    let mut calls = Vec::new();
    let mut counts: HashMap<&str, u64> = HashMap::new();
    let rows = facts.sections.iter().filter_map(|section| match section {
        Section::Calls(rows) => Some(rows),
        _ => None,
    });
    for row in rows.flatten().filter(|row| sites.contains(&row.id)) {
        let CallFact::Calls(call) = &row.data else {
            continue;
        };
        let [target] = Vec::as_slice(&call.targets) else {
            continue;
        };
        *counts.entry(call.source_module.as_str()).or_default() += 1;
        calls.push((
            row.id.clone(),
            ModuleName::as_str(&call.source_module).to_owned(),
            call.source_scope.clone(),
            target.clone(),
            row.evidence_ids.clone(),
        ));
    }
    let mut targets = direct_targets(facts);
    let mut constructors = HashSet::new();
    let mut written_calls = Vec::new();
    if let Some(owners) = constructed {
        targets.extend(owners.targets().iter().cloned());
        let witnessed: &[archkeel_store::OwnedCall] = owners.calls();
        for call in witnessed {
            let selected = if call.declaration.is_some() {
                *counts.entry(&call.module).or_default() += 2;
                constructors.insert(call.site.clone());
                &mut calls
            } else {
                &mut written_calls
            };
            selected.push((
                call.site.clone(),
                call.module.clone(),
                call.scope.clone(),
                call.target.clone(),
                call.evidence.clone(),
            ));
        }
    }
    let complete = facts.coverage.measures.iter().flatten().filter_map(|row| {
        let count = counts.get(row.module.as_str()).copied().unwrap_or(0);
        (count == row.calls_total).then(|| ModuleName::as_str(&row.module).to_owned())
    });
    let bodies = facts
        .function_call_counts
        .iter()
        .flatten()
        .cloned()
        .collect();
    Some(CallInventory {
        calls,
        written_calls,
        targets,
        constructors,
        complete: complete.collect(),
        bodies,
        actuals: live
            .iter()
            .filter_map(|(site, _, _, arguments)| Some((site.clone(), arguments.as_ref()?.clone())))
            .collect(),
        formals: direct_formals(facts),
    })
}

fn direct_formals(facts: &Facts) -> HashMap<String, Vec<archkeel_facts::nested::Parameter>> {
    facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match &row.data {
            SymbolFact::Function(function)
                if function.source_binding_unique == Some(true)
                    && Vec::is_empty(&function.decorators)
                    && function.lexical_parent_id.is_none()
                    && function.signature_complete == Some(true) =>
            {
                Some((function.qualified_name.clone(), function.parameters.clone()))
            }
            _ => None,
        })
        .collect()
}

fn direct_targets(facts: &Facts) -> HashSet<String> {
    let rows = facts.sections.iter().filter_map(|section| match section {
        Section::Symbols(rows) => Some(rows),
        _ => None,
    });
    rows.flatten()
        .filter_map(|row| match &row.data {
            SymbolFact::Function(function)
                if function.source_binding_unique == Some(true)
                    && Vec::is_empty(&function.decorators)
                    && function.lexical_parent_id.is_none() =>
            {
                Some(function.qualified_name.clone())
            }
            _ => None,
        })
        .collect()
}
