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
    /// The modules that hold the linked targets.
    modules: Vec<String>,
}

#[derive(Debug, Default)]
pub(super) struct OpenCalls {
    declarations: HashMap<String, HashSet<String>>,
    sites: HashMap<String, Vec<OpenCall>>,
}

impl OpenCalls {
    pub(super) fn of(facts: &Facts) -> Self {
        let mut found = Self::default();
        found.read_calls(facts);
        let symbols = facts.sections.iter().filter_map(|section| match section {
            Section::Symbols(records) => Some(records),
            _ => None,
        });
        for row in symbols.flatten() {
            let (module, name) = match row.payload() {
                SymbolFact::Class(data) => (&data.module, &data.name),
                SymbolFact::Function(data) | SymbolFact::Method(data) => (&data.module, &data.name),
                SymbolFact::Macro(data) => (&data.module, &data.name),
                SymbolFact::Constant(data) | SymbolFact::StaticConstant(data) => {
                    (&data.module, &data.name)
                }
                _ => continue,
            };
            found
                .declarations
                .entry(module.as_str().to_owned())
                .or_default()
                .insert(name.clone());
        }
        for file in &facts.files {
            if file.unrecorded_functions.is_empty() {
                continue;
            }
            let names = found.declarations.entry(file.module.as_str().to_owned());
            let written = file.unrecorded_functions.iter();
            let last = written.map(|name| {
                name.rsplit_once('.')
                    .map_or(name.as_str(), |(_, last)| last)
            });
            names.or_default().extend(last.map(str::to_owned));
        }
        found
    }

    fn read_calls(&mut self, facts: &Facts) {
        let calls = facts.sections.iter().filter_map(|section| match section {
            Section::Calls(records) => Some(records),
            _ => None,
        });
        let calls = calls.flatten().filter_map(|row| {
            let call = match row.payload() {
                CallFact::Calls(data)
                | CallFact::Call(data)
                | CallFact::ResolvedCall(data)
                | CallFact::PartiallyResolvedCall(data)
                | CallFact::UnresolvedCall(data) => data,
            };
            Some((call, call.open_name.as_ref()?, row.evidence_ids.first()?))
        });
        let mut calls = calls.peekable();
        if calls.peek().is_none() {
            return;
        }
        let locations: HashMap<_, _> = facts.evidence.iter().map(|site| (&site.id, site)).collect();
        let modules: HashSet<_> = facts
            .files
            .iter()
            .map(|file| file.module.as_str())
            .collect();
        for (call, name, evidence) in calls {
            let Some(site) = locations.get(evidence) else {
                continue;
            };
            let holders = call
                .targets
                .iter()
                .filter_map(|name| holder(name, &modules));
            let source = call.source_module.as_str().to_owned();
            self.sites.entry(source).or_default().push(OpenCall {
                name: name.clone(),
                evidence: evidence.as_str().to_owned(),
                file: site.file.clone(),
                line: site.line,
                modules: holders.map(str::to_owned).collect(),
            });
        }
    }

    pub(super) fn joined<'a>(parts: impl Iterator<Item = &'a mut Self>) -> Self {
        let mut found = Self::default();
        for calls in parts.map(std::mem::take) {
            found.declarations.extend(calls.declarations);
            found.sites.extend(calls.sites);
        }
        found
    }

    pub(super) fn any_in(&self, source: &str) -> bool {
        self.sites.contains_key(source)
    }

    pub(super) fn matching<'a>(
        calls: Option<&'a Self>,
        source: &str,
        target: &'a str,
    ) -> impl Iterator<Item = &'a OpenCall> {
        let names = calls.and_then(|calls| calls.declarations.get(target));
        let sites = calls.and_then(|calls| calls.sites.get(source));
        sites.into_iter().flatten().filter(move |site| {
            if site.modules.is_empty() {
                names.is_some_and(|names| names.contains(&site.name))
            } else {
                site.modules.iter().any(|module| module == target)
            }
        })
    }
}

/// The innermost scanned module that contains the qualified name.
fn holder<'a>(mut name: &'a str, modules: &HashSet<&str>) -> Option<&'a str> {
    loop {
        (name, _) = name.rsplit_once('.')?;
        if modules.contains(name) {
            return Some(name);
        }
    }
}
