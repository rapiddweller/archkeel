// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Rust callers and validated compiler targets to exact symbol locations for Explorer.

use std::collections::{BTreeMap, BTreeSet};

use crate::type_reach_facts::{CompilerCall, Definition};
use archkeel_facts::data::CallData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, Record, SymbolFact};

use crate::builder::Builder;
use crate::calls::proven_target;
use crate::site::Site;
use crate::tree::Module;
use crate::workspace::Workspace;
use crate::written_paths::{ModulePaths, Unproven};

/// A scanned function or method at its name: the place where a compiler or an analyzer points.
#[derive(Clone)]
pub(crate) struct Endpoint {
    pub(crate) id: FactId,
    pub(crate) module: ModuleName,
    pub(crate) qualified: String,
    body_end: i64,
    pub(crate) evidence: EvidenceId,
}

/// File, line, column and name of a definition. A duplicate anchor maps to `None`.
pub(crate) type Anchor<'a> = (&'a str, i64, i64, &'a str);
type SiteKey<'a> = (&'a str, i64, i64);

/// Why a written call has no compiler binding. Each cause stays distinct for Explorer and review.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Gap {
    NoEvidence,
    UnlinkableSpan,
    UnscannedTarget,
    TestBuildOnly,
}

impl Gap {
    fn reason(self) -> &'static str {
        match self {
            Self::NoEvidence => "no compiler call evidence",
            Self::UnlinkableSpan => "compiler call span does not link to one scanned caller",
            Self::UnscannedTarget => "compiler call target is not one scanned definition",
            Self::TestBuildOnly => Unproven::TestBuildOnly.reason(),
        }
    }
}

/// The compiler candidates of one call site in one caller. Several targets keep the site partial.
struct Candidates {
    call: CompilerCall,
    source: Endpoint,
    targets: Vec<Endpoint>,
    unscanned: usize,
}

impl Candidates {
    fn exact(&self) -> Option<&Endpoint> {
        match self.targets.as_slice() {
            [target] if self.unscanned == 0 => Some(target),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Selection {
    candidates: Vec<Candidates>,
    gaps: BTreeMap<(String, i64, i64), Gap>,
}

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

type AtSite<'a> = (
    &'a CompilerCall,
    &'a Endpoint,
    BTreeMap<&'a FactId, &'a Endpoint>,
    BTreeSet<&'a Definition>,
);

fn select(
    calls: &BTreeSet<CompilerCall>,
    definitions: &BTreeMap<Anchor<'_>, Option<Endpoint>>,
) -> Selection {
    let mut at_site: BTreeMap<_, AtSite<'_>> = BTreeMap::new();
    let mut gaps = BTreeMap::new();
    for call in calls {
        let site = (call.site.file.clone(), call.site.line, call.site.column);
        let Some(source) = endpoint(definitions, &call.source) else {
            gaps.entry(site).or_insert(Gap::UnlinkableSpan);
            continue;
        };
        // An expansion can point at the macro invocation before the generated function name.
        let owner = &call.source.at;
        if call.site.file != owner.file
            || (call.site.line, call.site.column) < (owner.line, owner.column)
            || call.site.end_line > source.body_end
        {
            gaps.entry(site).or_insert(Gap::UnlinkableSpan);
            continue;
        }
        let entry = at_site
            .entry((&source.id, &call.site))
            .or_insert_with(|| (call, source, BTreeMap::new(), BTreeSet::new()));
        match endpoint(definitions, &call.target) {
            Some(target) => {
                entry.2.insert(&target.id, target);
            }
            None => {
                entry.3.insert(&call.target);
            }
        }
    }
    let mut candidates = Vec::new();
    for (call, source, targets, unscanned) in at_site.into_values() {
        if targets.is_empty() {
            let site = (call.site.file.clone(), call.site.line, call.site.column);
            gaps.entry(site).or_insert(Gap::UnscannedTarget);
            continue;
        }
        candidates.push(Candidates {
            call: call.clone(),
            source: source.clone(),
            targets: targets.into_values().cloned().collect(),
            unscanned: unscanned.len(),
        });
    }
    Selection { candidates, gaps }
}

fn written_caller(
    module: &Module,
    call: &crate::definitions::Call,
    endpoints: &BTreeMap<Anchor<'_>, Option<Endpoint>>,
) -> Option<Endpoint> {
    let (name, site) = call.owner.as_ref()?;
    let source = endpoints
        .get(&(module.rel.as_str(), site.line, site.column, name.as_str()))?
        .as_ref()?;
    (source.module.as_str() == module.module && call.site.end_line <= source.body_end)
        .then(|| source.clone())
}

impl Builder {
    pub(crate) fn code_index_calls(&mut self, workspace: &Workspace, modules: &[Module]) {
        let calls: BTreeSet<_> = self
            .type_reach
            .iter_mut()
            .flat_map(|facts| std::mem::take(&mut facts.compiler_calls))
            .collect();
        // Navigation-only bodies confer no authority on either end of a compiler witness.
        let Selection { candidates, gaps } = if calls.is_empty() {
            Selection::default()
        } else {
            select(&calls, &self.definition_anchors())
        };
        let callers = self.caller_anchors();
        let mut covered: BTreeSet<SiteKey<'_>> = BTreeSet::new();
        for found in &candidates {
            let at = &found.call.site;
            covered.insert((&at.file, at.line, at.column));
        }
        let mut written = Vec::new();
        for module in modules {
            let mut open = Vec::new();
            let file = module.rel.as_str();
            let known = |site: &Site| covered.contains(&(file, site.line, site.column));
            let gap = |site: &Site| {
                gaps.get(&(module.rel.clone(), site.line, site.column))
                    .copied()
            };
            for call in module
                .scan
                .call_sites()
                .iter()
                .filter(|call| !known(&call.site) && !call.callee.as_ref().is_some_and(known))
            {
                let cause = gap(&call.site)
                    .or_else(|| call.callee.as_ref().and_then(gap))
                    .unwrap_or(Gap::NoEvidence);
                let caller = written_caller(module, call, &callers);
                open.push((call, cause, caller));
            }
            written.push((module, open));
        }
        drop(callers);
        for found in &candidates {
            self.compiler_call(found);
        }
        let paths = self.written_paths(workspace, modules);
        for (module, open) in written {
            let names = paths.of(module);
            for (call, cause, caller) in open {
                self.written_code_call(&names, call, cause, caller);
            }
        }
        self.calls
            .sort_by(|left, right| left.fact_id().cmp(right.fact_id()));
    }

    /// The syntax proves the same direct calls as in a scan without the index. A compiler gap at
    /// the site keeps the call open.
    fn written_code_call(
        &mut self,
        names: &ModulePaths<'_>,
        call: &crate::definitions::Call,
        cause: Gap,
        caller: Option<Endpoint>,
    ) {
        let found = names.resolve(call);
        if cause == Gap::NoEvidence && proven_target(names, call, &found).is_some() {
            self.call(names, call, &found, None);
        } else {
            let cause = match (cause, &found.target) {
                (Gap::NoEvidence, Err(Unproven::TestBuildOnly)) => Gap::TestBuildOnly,
                _ => cause,
            };
            self.unresolved_code_call(names.module, call, cause, caller);
        }
    }

    pub(crate) fn definition_anchors(&self) -> BTreeMap<Anchor<'_>, Option<Endpoint>> {
        self.anchors(false)
    }

    fn caller_anchors(&self) -> BTreeMap<Anchor<'_>, Option<Endpoint>> {
        self.anchors(true)
    }

    fn anchors(&self, callers: bool) -> BTreeMap<Anchor<'_>, Option<Endpoint>> {
        let mut endpoints = BTreeMap::new();
        for row in &self.symbols {
            if !callers && self.body_callers.contains(row.fact_id()) {
                continue;
            }
            let (SymbolFact::Function(data) | SymbolFact::Method(data)) = row.payload() else {
                continue;
            };
            let Some((place_id, place)) = row
                .evidence_ids
                .first()
                .and_then(|id| self.evidence.get(id.as_str()).map(|place| (id, place)))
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
                    evidence: place_id.clone(),
                }));
        }
        endpoints
    }

    /// One target binds the call exactly. Several targets, or a target outside the scan, keep
    /// every scanned candidate with its definition evidence and never set a compiler binding.
    fn compiler_call(&mut self, found: &Candidates) {
        let Candidates { call, source, .. } = found;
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
        let exact = found.exact();
        let mut data = CallData::new(
            call.excerpt.clone(),
            (source.module.clone(), source.qualified.clone()),
            if exact.is_some() {
                Status::Resolved
            } else {
                Status::PartiallyResolved
            },
            found.targets.iter().map(|t| t.qualified.clone()).collect(),
        );
        data.source_file = Some(at.file.clone());
        data.source_definition_id = Nullable::Value(source.id.clone());
        data.compiler_target = exact.map(|target| target.id.clone());
        data.reason = if exact.is_none() {
            data.candidate_count =
                i64::try_from(found.targets.len() + found.unscanned).unwrap_or(i64::MAX);
            data.candidates_truncated = found.unscanned > 0;
            data.target_evidence_ids =
                Some(found.targets.iter().map(|t| t.evidence.clone()).collect());
            Some("conflicting compiler call targets".to_owned())
        } else if call.macro_callsite {
            Some("compiler selected this call at the macro invocation".to_owned())
        } else {
            None
        };
        let mut parts = vec![Part::Text(source.id.as_str())];
        parts.extend(found.targets.iter().map(|t| Part::Text(t.id.as_str())));
        parts.extend([
            Part::Text(&at.file),
            Part::Number(at.line),
            Part::Number(at.column),
            Part::Number(at.end_line),
            Part::Number(at.end_column),
        ]);
        let title = match exact {
            Some(target) => format!("Call to {}", target.qualified),
            None => format!("Call with conflicting compiler targets: {}", call.excerpt),
        };
        self.calls.push(Record {
            id: FactId::new(stable_id("RSCOMPILEDCALL", &parts)),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title,
            subjects: vec![source.qualified.clone()],
            evidence_ids: vec![evidence],
            fact_ids: Vec::new(),
            data: CallFact::Calls(data),
        });
    }

    fn unresolved_code_call(
        &mut self,
        module: &Module,
        call: &crate::definitions::Call,
        cause: Gap,
        caller: Option<Endpoint>,
    ) {
        let source = caller
            .as_ref()
            .map_or(&module.module, |owner| &owner.qualified);
        let mut data = CallData::new(
            call.expression.clone(),
            (ModuleName::new(&module.module), source.clone()),
            Status::Unresolved,
            Vec::new(),
        );
        data.source_file = Some(module.rel.clone());
        if let Some(owner) = &caller {
            data.source_definition_id = Nullable::Value(owner.id.clone());
        }
        data.reason = Some(cause.reason().to_owned());
        let evidence = self.cite_span(&module.rel, &call.site);
        self.calls.push(Record {
            id: crate::calls::call_id(&module.module, &module.rel, call),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("Unresolved call to {}", call.expression),
            subjects: vec![source.clone()],
            evidence_ids: vec![evidence],
            fact_ids: Vec::new(),
            data: CallFact::Calls(data),
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/call_sources_tests.rs"]
mod tests;
