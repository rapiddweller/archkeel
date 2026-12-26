// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Pyrefly occurrences to written Python calls and declarations.

mod run;
mod scip;

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{Coverage, SourceCallCandidate};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::{CallFact, FactData, Record, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use self::scip::{Document, Index, Occurrence, Symbol};
use super::declared::found::CallIndex;
use crate::claims::{WrittenBindings, PYREFLY_PRODUCER};
use crate::module::definition::Def;
use crate::module::Module;

pub(super) use run::start;
use run::Run;

type Anchor<'a> = (&'a str, usize, usize);
/// `None` marks a written definition without a record in this scan.
type DeclarationIndex<'a> = HashMap<Anchor<'a>, Option<&'a Record<SymbolFact>>>;

pub(super) fn collect<'a>(
    pending: Result<Run, String>,
    modules: &'a [Module],
    calls: &CallIndex<'_>,
    symbols: impl Iterator<Item = &'a Record<SymbolFact>>,
    written: &WrittenBindings<'_>,
    coverage: &mut Coverage,
) -> Vec<SourceCallCandidate> {
    let index = match pending.and_then(Run::finish) {
        Ok(index) => index,
        Err(why) => {
            coverage
                .source_call_limitations
                .push(format!("Python call navigation: {why}"));
            return Vec::new();
        }
    };
    let documents = selected_documents(&index, modules, coverage);
    let limits = &mut coverage.source_call_limitations;
    let declarations = declarations(modules, symbols);
    let targets = last_anchors(&documents, &declarations);

    let written_calls = written_calls(modules);
    let mut unrecorded = Vec::new();
    let mut candidates = Vec::new();
    let references = documents.iter().flat_map(|(module, doc)| {
        doc.occurrences()
            .map(move |occurrence| (*module, occurrence))
    });
    for (module, occurrence) in references {
        let Some(declarations) = targets.get(&occurrence.symbol) else {
            continue;
        };
        let Some(key) = anchor(module, &occurrence).filter(|key| written_calls.contains(key))
        else {
            continue;
        };
        let site = calls.by_callee.get(&key);
        if site.is_none() || declarations.iter().any(Option::is_none) {
            unrecorded.push((module.rel.as_str(), occurrence.line + 1));
        }
        let Some(site) = site.copied().flatten() else {
            continue;
        };
        let CallFact::Calls(call) = site.payload() else {
            continue;
        };
        for declaration in declarations.iter().flatten() {
            let fields = declaration.payload().fields();
            let (Some(target), Some(target_module), Some(at), Some(from)) = (
                fields.qualified_name,
                fields.module.flatten(),
                declaration.evidence_ids.first(),
                site.evidence_ids.first(),
            ) else {
                continue;
            };
            if !written.agrees(call, target) {
                limits.push(format!(
                    "{}:{}: Pyrefly and the written binding name different declarations",
                    module.rel,
                    occurrence.line + 1
                ));
                continue;
            }
            candidates.push(SourceCallCandidate {
                source_module: call.source_module.as_str().to_owned(),
                target_module: target_module.to_owned(),
                target: target.to_owned(),
                expression: call.expression.clone(),
                call_evidence: from.clone(),
                declaration_evidence: at.clone(),
                call_id: site.fact_id().clone(),
                declaration_id: declaration.fact_id().clone(),
                binding: NavigationBinding::Analyzer {
                    producer: PYREFLY_PRODUCER.to_owned(),
                },
                trust: NavigationTrust::Linked,
            });
        }
    }
    candidates.sort_unstable_by(|a, b| {
        (&a.call_id, &a.declaration_id).cmp(&(&b.call_id, &b.declaration_id))
    });
    candidates.dedup_by(|a, b| a.call_id == b.call_id && a.declaration_id == b.declaration_id);
    unrecorded.sort_unstable();
    unrecorded.dedup();
    if let Some((file, line)) = unrecorded.first() {
        limits.push(format!(
            "{file}:{line}: the call or its definition has no record in this scan; {} such calls have no link",
            unrecorded.len()
        ));
    }
    limits.sort_unstable();
    limits.dedup();
    candidates
}

fn written_calls(modules: &[Module]) -> HashSet<Anchor<'_>> {
    let mut found = HashSet::new();
    for module in modules {
        any_over_body(&module.tree.body, |expr| {
            if let Expr::Call(call) = expr {
                let callee = match call.func.as_ref() {
                    Expr::Name(name) => name.range(),
                    Expr::Attribute(attr) => attr.attr.range(),
                    _ => return false,
                };
                found.insert((
                    module.rel.as_str(),
                    callee.start().to_usize(),
                    callee.end().to_usize(),
                ));
            }
            false
        });
    }
    found
}

fn last_anchors<'index, 'source>(
    documents: &[(&'source Module, Document<'index>)],
    declarations: &DeclarationIndex<'source>,
) -> HashMap<Symbol<'index>, Vec<Option<&'source Record<SymbolFact>>>> {
    let mut targets: HashMap<_, Vec<_>> = HashMap::new();
    let mut last = HashMap::new();
    for (module, doc) in documents {
        for occurrence in doc.occurrences() {
            let Some(key @ (_, offset, _)) = anchor(module, &occurrence) else {
                continue;
            };
            let Some(&declaration) = declarations.get(&key) else {
                continue;
            };
            let name = declaration.and_then(|row| row.payload().fields().qualified_name);
            // Pyrefly marks later declarations of the same symbol as references.
            let selected = last
                .entry((occurrence.symbol, name))
                .or_insert((offset, declaration));
            if offset > selected.0 {
                *selected = (offset, declaration);
            }
        }
        for ((symbol, _), (_, declaration)) in last.drain() {
            targets.entry(symbol).or_default().push(declaration);
        }
    }
    targets
}

fn selected_documents<'index, 'source>(
    index: &'index Index,
    modules: &'source [Module],
    coverage: &mut Coverage,
) -> Vec<(&'source Module, Document<'index>)> {
    let by_path: HashMap<_, _> = modules
        .iter()
        .map(|module| (module.rel.as_str(), module))
        .collect();
    let selected: Vec<_> = index
        .documents()
        .filter_map(|doc| Some((by_path.get(doc.path()).copied()?, doc)))
        .collect();
    let reported: HashSet<_> = selected
        .iter()
        .map(|(module, _)| module.rel.as_str())
        .collect();
    let empty: HashSet<_> = selected
        .iter()
        .filter_map(|(module, doc)| doc.is_empty().then_some(module.rel.as_str()))
        .collect();
    coverage.source_call_limitations.extend(
        modules
            .iter()
            .filter(|module| !reported.contains(module.rel.as_str()))
            .map(|module| format!("{}: Pyrefly omitted the selected source file", module.rel)),
    );
    for file in coverage
        .measures
        .iter()
        .flatten()
        .filter(|file| file.calls_total > 0)
    {
        if empty.contains(file.file.as_str()) {
            coverage.source_call_limitations.push(format!(
                "{}: Pyrefly reported no occurrences for written calls",
                file.file
            ));
        }
    }
    selected
}

fn anchor<'a>(module: &'a Module, occurrence: &Occurrence<'_>) -> Option<Anchor<'a>> {
    let (line, offset) = module.line(occurrence.line)?;
    let bytes = occurrence.bytes(line)?;
    Some((
        module.rel.as_str(),
        offset + bytes.start,
        offset + bytes.end,
    ))
}

fn declarations<'a>(
    modules: &'a [Module],
    symbols: impl Iterator<Item = &'a Record<SymbolFact>>,
) -> DeclarationIndex<'a> {
    let by_evidence: HashMap<_, _> = symbols
        .filter_map(|row| match row.payload() {
            SymbolFact::Method(_) | SymbolFact::Function(_) | SymbolFact::Class(_) => {
                Some((row.evidence_ids.first()?.as_str(), row))
            }
            _ => None,
        })
        .collect();
    let mut index = HashMap::new();
    for module in modules {
        let mut reader = Declarations {
            module,
            by_evidence: &by_evidence,
            index: &mut index,
        };
        reader.visit_body(&module.tree.body);
    }
    index
}

struct Declarations<'a, 'b> {
    module: &'a Module,
    by_evidence: &'b HashMap<&'a str, &'a Record<SymbolFact>>,
    index: &'b mut DeclarationIndex<'a>,
}

impl<'a> Visitor<'a> for Declarations<'a, '_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let named = match stmt {
            Stmt::ClassDef(node) => Some((Def::Class(node), &node.name)),
            Stmt::FunctionDef(node) => Some((Def::Function(node), &node.name)),
            _ => None,
        };
        if let Some((def, name)) = named {
            let evidence = self.module.evidence_id(&def.range(self.module.text()));
            self.index.insert(
                (
                    self.module.rel.as_str(),
                    name.start().to_usize(),
                    name.end().to_usize(),
                ),
                self.by_evidence.get(evidence.as_str()).copied(),
            );
        }
        visitor::walk_stmt(self, stmt);
    }
}
