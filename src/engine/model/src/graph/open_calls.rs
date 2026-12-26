// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Relate a written call name to declarations without inferring a target.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Facts;
use archkeel_facts::{CallFact, Section, SymbolFact};

/// A written call whose static binding is open.
#[derive(Debug)]
pub struct OpenCall {
    /// The callee name in the source.
    pub name: String,
    /// The location ID of the call.
    pub evidence: String,
    /// The repository-relative path of the call.
    pub file: String,
    /// The line of the call.
    pub line: i64,
}

#[derive(Debug, Default)]
pub(super) struct OpenCalls {
    declarations: HashMap<String, HashSet<String>>,
    sites: HashMap<String, Vec<OpenCall>>,
}

impl OpenCalls {
    pub(super) fn of(facts: &Facts) -> Self {
        let mut found = Self::default();
        let mut calls = facts
            .sections
            .iter()
            .filter_map(|section| match section {
                Section::Calls(records) => Some(records),
                _ => None,
            })
            .flatten()
            .filter_map(|row| {
                let call = match row.payload() {
                    CallFact::Calls(data)
                    | CallFact::Call(data)
                    | CallFact::ResolvedCall(data)
                    | CallFact::PartiallyResolvedCall(data)
                    | CallFact::UnresolvedCall(data) => data,
                };
                Some((call, call.open_name.as_ref()?, row.evidence_ids.first()?))
            })
            .peekable();
        if calls.peek().is_some() {
            let locations: HashMap<_, _> =
                facts.evidence.iter().map(|site| (&site.id, site)).collect();
            for (call, name, evidence) in calls {
                if let Some(site) = locations.get(evidence) {
                    found
                        .sites
                        .entry(call.source_module.as_str().to_owned())
                        .or_default()
                        .push(OpenCall {
                            name: name.clone(),
                            evidence: evidence.as_str().to_owned(),
                            file: site.file.clone(),
                            line: site.line,
                        });
                }
            }
        }
        for section in &facts.sections {
            if let Section::Symbols(records) = section {
                for row in records {
                    let (module, name) = match row.payload() {
                        SymbolFact::Class(data) => (&data.module, &data.name),
                        SymbolFact::Function(data) | SymbolFact::Method(data) => {
                            (&data.module, &data.name)
                        }
                        SymbolFact::Macro(data) => (&data.module, &data.name),
                        _ => continue,
                    };
                    found
                        .declarations
                        .entry(module.as_str().to_owned())
                        .or_default()
                        .insert(name.clone());
                }
            }
        }
        found
    }

    pub(super) fn extend(&mut self, calls: Self) {
        self.declarations.extend(calls.declarations);
        self.sites.extend(calls.sites);
    }

    pub(super) fn matching<'a>(
        calls: Option<&'a Self>,
        source: &str,
        target: &str,
    ) -> impl Iterator<Item = &'a OpenCall> {
        let names = calls.and_then(|calls| calls.declarations.get(target));
        let sites = calls.and_then(|calls| calls.sites.get(source));
        sites
            .into_iter()
            .flatten()
            .filter(move |site| names.is_some_and(|names| names.contains(&site.name)))
    }
}
