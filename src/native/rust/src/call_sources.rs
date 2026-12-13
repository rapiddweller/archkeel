// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind validated Rust compiler calls to exact written symbol receipts for Explorer.

use std::collections::{BTreeMap, BTreeSet};

use crate::type_reach_facts::{CompilerCall, Definition};
use archkeel_facts::data::CallData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, Record, SymbolFact};

use crate::builder::Builder;
use crate::site::Site;
use crate::tree::Module;

#[derive(Clone)]
struct Endpoint {
    id: FactId,
    module: ModuleName,
    qualified: String,
    body_end: i64,
}

type Anchor<'a> = (&'a str, i64, i64, &'a str);
type SiteKey<'a> = (&'a str, i64, i64);

fn endpoint<'a>(
    definitions: &'a BTreeMap<Anchor<'_>, Option<Endpoint>>,
    definition: &'a Definition,
) -> Option<&'a Endpoint> {
    let at = &definition.at;
    definitions
        .get(&(
            at.file.as_str(),
            at.line,
            at.column,
            definition.name.as_str(),
        ))?
        .as_ref()
}

fn proven(
    calls: &BTreeSet<CompilerCall>,
    definitions: &BTreeMap<Anchor<'_>, Option<Endpoint>>,
) -> Vec<(CompilerCall, Endpoint, Endpoint)> {
    let mut at_site = BTreeMap::new();
    for call in calls {
        let (Some(source), Some(target)) = (
            endpoint(definitions, &call.source),
            endpoint(definitions, &call.target),
        ) else {
            continue;
        };
        // An expansion can point at the macro invocation before the generated function name.
        let owner = &call.source.at;
        if call.site.file != owner.file
            || (call.site.line, call.site.column) < (owner.line, owner.column)
            || call.site.end_line > source.body_end
        {
            continue;
        }
        let entry = at_site
            .entry((&source.id, &call.site))
            .or_insert(Some((call, source, target)));
        if entry.is_some_and(|(_, _, selected)| selected.id != target.id) {
            *entry = None;
        }
    }
    at_site
        .into_values()
        .flatten()
        .map(|(call, source, target)| (call.clone(), source.clone(), target.clone()))
        .collect()
}

impl Builder {
    pub(crate) fn code_index_calls(&mut self, modules: &[Module]) {
        let calls: BTreeSet<_> = self
            .type_reach
            .iter_mut()
            .flat_map(|facts| std::mem::take(&mut facts.compiler_calls))
            .collect();
        let endpoints = self.compiler_endpoints();
        let known = proven(&calls, &endpoints);
        drop(endpoints);

        let mut covered: BTreeSet<SiteKey<'_>> = BTreeSet::new();
        for (call, source, target) in &known {
            covered.insert((&call.site.file, call.site.line, call.site.column));
            self.compiler_call(call, source, target);
        }
        for module in modules {
            self.unresolved_code_calls(module, &covered);
        }
        self.calls
            .sort_by(|left, right| left.fact_id().cmp(right.fact_id()));
    }

    fn unresolved_code_calls(&mut self, module: &Module, covered: &BTreeSet<SiteKey<'_>>) {
        let known = |site: &Site| covered.contains(&(module.rel.as_str(), site.line, site.column));
        for call in module.scan.call_sites() {
            if !known(&call.site) && !call.callee.as_ref().is_some_and(known) {
                self.unresolved_code_call(module, call);
            }
        }
    }

    fn compiler_endpoints(&self) -> BTreeMap<Anchor<'_>, Option<Endpoint>> {
        let mut endpoints = BTreeMap::new();
        for row in &self.symbols {
            let (SymbolFact::Function(data) | SymbolFact::Method(data)) = row.payload() else {
                continue;
            };
            let Some(place) = row
                .evidence_ids
                .first()
                .and_then(|id| self.evidence.get(id.as_str()))
            else {
                continue;
            };
            let key = (
                place.file.as_str(),
                place.line,
                place.column,
                data.name.as_str(),
            );
            endpoints
                .entry(key)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(Endpoint {
                    id: row.fact_id().clone(),
                    module: data.module.clone(),
                    qualified: data.qualified_name.clone(),
                    body_end: data.body_end_line.unwrap_or(place.line),
                }));
        }
        endpoints
    }

    fn compiler_call(&mut self, call: &CompilerCall, source: &Endpoint, target: &Endpoint) {
        let at = &call.site;
        let evidence = self.cite_span(
            &at.file,
            &Site {
                line: at.line,
                column: at.column,
                end_line: at.end_line,
                excerpt: call.excerpt.clone(),
            },
        );
        let mut data = CallData::new(
            call.excerpt.clone(),
            (source.module.clone(), source.qualified.clone()),
            Status::Resolved,
            vec![target.qualified.clone()],
        );
        data.source_file = Some(at.file.clone());
        data.source_definition_id = Nullable::Value(source.id.clone());
        data.compiler_target = Some(target.id.clone());
        if call.macro_callsite {
            data.reason = Some("compiler selected this call at the macro invocation".to_owned());
        }
        self.calls.push(Record {
            id: FactId::new(stable_id(
                "RSCOMPILEDCALL",
                &[
                    Part::Text(source.id.as_str()),
                    Part::Text(target.id.as_str()),
                    Part::Text(&at.file),
                    Part::Number(at.line),
                    Part::Number(at.column),
                    Part::Number(at.end_line),
                    Part::Number(at.end_column),
                ],
            )),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("Call to {}", target.qualified),
            subjects: vec![source.qualified.clone()],
            evidence_ids: vec![evidence],
            fact_ids: Vec::new(),
            data: CallFact::Calls(data),
        });
    }

    fn unresolved_code_call(&mut self, module: &Module, call: &crate::definitions::Call) {
        let mut data = CallData::new(
            call.expression.clone(),
            (ModuleName::new(&module.module), module.module.clone()),
            Status::Unresolved,
            Vec::new(),
        );
        data.source_file = Some(module.rel.clone());
        data.reason = Some("no unique compiler call evidence".to_owned());
        let evidence = self.cite_span(&module.rel, &call.site);
        self.calls.push(Record {
            id: crate::calls::call_id(&module.module, &module.rel, call),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("Unresolved call to {}", call.expression),
            subjects: vec![module.module.clone()],
            evidence_ids: vec![evidence],
            fact_ids: Vec::new(),
            data: CallFact::Calls(data),
        });
    }
}
