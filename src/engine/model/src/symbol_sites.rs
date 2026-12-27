// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The edges of the symbol table (AD-512): the call, reference, base and construction sites,
//! and the value bindings of call results.
//!
//! Reference engine: `ir/source_graph.py` `_relationships`, `_site_relationship`, `_endpoint`,
//! `_source_endpoint`, `_value_bindings` and `_construction_sites` at release 4.0.1. A site is
//! resolved only with the status `resolved`, one written name, a candidate count of one, an
//! explicit `candidates_truncated: false` and one target entity. A name that no record defines
//! is a referenced entity, which a defined target never matches.

use archkeel_contract::{EntityKind, RelationshipKind, ResolutionKind};
use archkeel_facts::data::{CallData, ClassData, ReferenceData};
use archkeel_facts::envelope::Facts;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, Record, ReferenceFact, Section, SymbolFact};

use crate::symbols::resolution;
use crate::symbols::{evidence, module_id, parse, BaseReceipt, Edge, Entity, Symbols};

/// The parts of one site record that `_site_relationship` reads.
struct Site<'r> {
    reason: Option<String>,
    fact_id: Option<String>,
    kind: RelationshipKind,
    source: String,
    names: &'r [String],
    status: Status,
    count: Option<i64>,
    truncated: Option<bool>,
    open_member: Option<String>,
    evidence: Vec<String>,
}

/// Add the edges of the calls, the references and the bases to the table.
pub(crate) fn sites(table: &mut Symbols, facts: &Facts, symbols: &[Record<SymbolFact>]) {
    for section in &facts.sections {
        if let Section::Calls(records) = section {
            for record in records {
                call(table, record);
            }
        }
    }
    for section in &facts.sections {
        if let Section::References(records) = section {
            for record in records {
                reference(table, record);
            }
        }
    }
    for record in symbols {
        if let SymbolFact::Class(data) = record.payload() {
            bases(table, record, data);
        }
    }
}

/// The base edges of one class, and whether each of its base edges is resolved.
fn bases(table: &mut Symbols, record: &Record<SymbolFact>, data: &ClassData) {
    let mut resolved = true;
    for base in &data.base_declarations {
        let Some(kind) = parse::<RelationshipKind>(base.relationship_kind.as_str()) else {
            table.refuse("a base has no relationship kind");
            continue;
        };
        let site = Site {
            reason: None,
            fact_id: None,
            kind,
            source: record.fact_id().as_str().to_owned(),
            names: &base.targets,
            status: base.status,
            count: Some(base.candidate_count),
            truncated: base.candidates_truncated,
            open_member: None,
            evidence: evidence(&base.evidence_ids),
        };
        resolved &= edge(table, site) == Some(ResolutionKind::Resolved);
    }
    table.bases.insert(
        record.fact_id().as_str().to_owned(),
        BaseReceipt {
            resolved,
            stable_owner: data.source_member_owner_static == Some(true),
        },
    );
}

fn call(table: &mut Symbols, record: &Record<CallFact>) {
    let data: &CallData = match record.payload() {
        CallFact::Calls(data)
        | CallFact::Call(data)
        | CallFact::ResolvedCall(data)
        | CallFact::PartiallyResolvedCall(data)
        | CallFact::UnresolvedCall(data) => data,
    };
    let Some(source) = source(
        table,
        record.fact_id().as_str(),
        (Some(&data.source_module), &data.source_scope),
        &data.source_definition_id,
    ) else {
        return;
    };
    let site = Site {
        reason: data.reason.clone(),
        fact_id: Some(record.fact_id().as_str().to_owned()),
        kind: RelationshipKind::Calls,
        source: source.clone(),
        names: &data.targets,
        status: data.status,
        count: Some(data.candidate_count),
        truncated: Some(data.candidates_truncated),
        open_member: data.open_member.clone(),
        evidence: evidence(&record.evidence_ids),
    };
    let complete = complete(&site);
    edge(table, site);
    let bindings = match &data.result_bindings {
        Some(sites) => crate::symbol_values::bindings(table, &source, sites, &record.evidence_ids),
        None => Vec::new(),
    };
    if let Nullable::Value(found) = &data.construction {
        let cited = (source.as_str(), record.evidence_ids.as_slice());
        crate::symbol_values::construction(table, (data, complete, found), cited, &bindings);
    }
}

fn reference(table: &mut Symbols, record: &Record<ReferenceFact>) {
    let id = record.fact_id().as_str();
    let ((module, scope), names, status, count, definition) = match record.payload() {
        ReferenceFact::SourceRole(data) => {
            let written = (None, &data.source_scope);
            (written, &data.targets, data.status, None, None)
        }
        ReferenceFact::References(data)
        | ReferenceFact::Reference(data)
        | ReferenceFact::ValueReference(data)
        | ReferenceFact::AttributeReference(data) => (
            (Some(&data.source_module), &data.source_scope),
            &data.targets,
            data.status,
            data.candidate_count,
            Some(data),
        ),
    };
    let absent = Nullable::Absent;
    let declared = definition.map_or(&absent, |data| &data.source_definition_id);
    let Some(mut source) = source(table, id, (module, scope), declared) else {
        return;
    };
    if let Some(data) = definition {
        match declaration(table, data, &source) {
            Ok(Some(found)) => source = found,
            Ok(None) => {}
            Err(why) => return table.refuse(why),
        }
    }
    let site = Site {
        reason: definition.and_then(|data| data.reason.clone()),
        fact_id: Some(record.fact_id().as_str().to_owned()),
        kind: RelationshipKind::References,
        source,
        names,
        status,
        count,
        truncated: definition.and_then(|data| data.candidates_truncated),
        open_member: definition.and_then(|data| data.open_member.clone()),
        evidence: evidence(&record.evidence_ids),
    };
    edge(table, site);
}

/// `_declaration_endpoint`: the operation that a reference declares, when it names one.
fn declaration(
    table: &Symbols,
    data: &ReferenceData,
    owner: &str,
) -> Result<Option<String>, &'static str> {
    match (&data.declaration_scope, &data.declaration_definition_id) {
        (None, None) => Ok(None),
        (Some(scope), Some(identity)) => {
            let found = table.resolving(scope).into_iter().any(|index| {
                let entity = &table.entities[index];
                entity.id == identity.as_str()
                    && matches!(entity.kind, EntityKind::Method | EntityKind::Function)
                    && entity.parent.as_deref() == Some(owner)
            });
            if found {
                Ok(Some(identity.as_str().to_owned()))
            } else {
                Err("a reference declaration matches no operation")
            }
        }
        _ => Err("a reference declaration needs a scope and a definition id"),
    }
}

/// `_source_endpoint`: the entity of the scope of a site, written as its module and its name.
fn source(
    table: &mut Symbols,
    record: &str,
    (module, name): (Option<&ModuleName>, &str),
    declared: &Nullable<archkeel_facts::ids::FactId>,
) -> Option<String> {
    match declared {
        Nullable::Value(identity) => {
            if table.named(name).iter().any(|id| id == identity.as_str()) {
                Some(identity.as_str().to_owned())
            } else {
                table.refuse("a source definition does not match its scope");
                None
            }
        }
        // A missing declaration does not borrow another definition with the same name.
        Nullable::Null => {
            let id = format!("refscope:{record}");
            let mut entity = Entity::named(id.clone(), EntityKind::Symbol, name, Vec::new());
            entity.defined = false;
            table.insert(entity, false);
            Some(id)
        }
        // Code outside each definition runs in its module, also when a function has the module name.
        Nullable::Absent
            if module.is_some_and(|module| module.as_str() == name)
                && table.get(&module_id(name)).is_some() =>
        {
            Some(module_id(name))
        }
        Nullable::Absent => {
            let found = endpoint(table, name);
            if found.len() == 1 {
                found.into_iter().next()
            } else {
                table.refuse("an ambiguous source scope has no definition id");
                None
            }
        }
    }
}

/// `_endpoint`: the entities named `name`, or one new referenced entity.
pub(crate) fn endpoint(table: &mut Symbols, name: &str) -> Vec<String> {
    let known = table.named(name);
    if !known.is_empty() {
        return known;
    }
    vec![referenced(table, name)]
}

/// The entity of a name that no record defines.
fn referenced(table: &mut Symbols, name: &str) -> String {
    let id = format!("ref:{name}");
    let mut entity = Entity::named(id.clone(), EntityKind::Symbol, name, Vec::new());
    entity.defined = false;
    table.insert(entity, true);
    id
}

/// True when the record names one candidate and states that its list is complete. An absent
/// count or truncation flag proves nothing.
fn complete(site: &Site<'_>) -> bool {
    site.names.len() == 1 && site.count == Some(1) && site.truncated == Some(false)
}

/// `_site_relationship`: one edge of a site. The targets are the entities of each name, once.
/// The resolution of the edge, or `None` when the table refuses the site.
fn edge(table: &mut Symbols, site: Site<'_>) -> Option<ResolutionKind> {
    let mut targets: Vec<String> = Vec::new();
    let mut single = true;
    for name in site.names {
        let mut ids = endpoint(table, name);
        if site.kind == RelationshipKind::Calls {
            // Nobody can call a module, but a function can have its name, also without a record.
            let module = |entity: &Entity| entity.kind == EntityKind::Module;
            ids.retain(|id| !table.get(id).is_some_and(module));
            if ids.is_empty() {
                ids.push(referenced(table, name));
            }
        }
        // Each part of an overloaded function has a binding record. The parts are one target.
        let binding = |id: &String| {
            table
                .get(id)
                .is_some_and(|row| row.kind == EntityKind::Binding)
        };
        single &= ids.len() == 1 || ids.iter().all(binding);
        for id in ids {
            if !targets.contains(&id) {
                targets.push(id);
            }
        }
    }
    let refusal = |table: &mut Symbols, why: &str| {
        table.refuse(why);
        None
    };
    let status = match (site.kind, site.status) {
        (RelationshipKind::Calls, Status::Decided)
            if site.names.is_empty() && site.count == Some(0) && site.truncated == Some(false) =>
        {
            ResolutionKind::NotApplicable
        }
        (RelationshipKind::Calls, Status::Decided) => {
            return refusal(table, "a decided call does not prove an empty target set");
        }
        (_, status) => match resolution(status) {
            Some(status) => status,
            None => return refusal(table, "a site has no resolution status"),
        },
    };
    let names = i64::try_from(site.names.len()).unwrap_or(i64::MAX);
    if site.count.is_some_and(|count| count < names) {
        return refusal(table, "a candidate count is smaller than its targets");
    }
    if status == ResolutionKind::Unresolved && !targets.is_empty() {
        return refusal(table, "an unresolved site has candidates");
    }
    let resolved = status == ResolutionKind::Resolved && complete(&site) && targets.len() == 1;
    let resolution = if status == ResolutionKind::NotApplicable {
        ResolutionKind::NotApplicable
    } else if resolved {
        ResolutionKind::Resolved
    } else if status == ResolutionKind::Unresolved {
        ResolutionKind::Unresolved
    } else {
        ResolutionKind::Partial
    };
    let several = site.status == Status::Resolved && site.truncated == Some(false);
    table.edges.push(Edge {
        exhaustive: several && site.count == Some(names) && single,
        open_member: site.open_member,
        reason: site.reason,
        fact_id: site.fact_id,
        kind: site.kind,
        source: site.source,
        target: resolved.then(|| targets.remove(0)),
        candidates: targets,
        resolution,
        evidence: site.evidence,
    });
    Some(resolution)
}

#[cfg(test)]
#[path = "../tests/unit/symbol_sites_tests.rs"]
mod tests;
