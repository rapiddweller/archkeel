// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Pyrefly occurrences to written Python calls and declarations.

mod receivers;
mod run;
mod scip;

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::CallData;
use archkeel_facts::envelope::{Coverage, SourceCallCandidate};
use archkeel_facts::ids::FactId;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Status, Use};
use archkeel_facts::{CallFact, FactData, Record, ReferenceFact, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use self::scip::{Document, Index, Occurrence, Symbol};
use super::declared::found::{callee_range, place, CallIndex, Sites};
use crate::claims::{WrittenBindings, PYREFLY_PRODUCER};
use crate::module::definition::Def;
use crate::module::Module;

pub(super) use run::start;
use run::Run;

type Anchor<'a> = (&'a str, usize, usize);
/// `None` marks a written definition without a record in this scan.
type DeclarationIndex<'a> = HashMap<Anchor<'a>, Option<&'a Record<SymbolFact>>>;

/// What Pyrefly names at the site of a call or an attribute.
#[derive(Default)]
struct Target {
    /// The named targets. A call without one goes to code outside the project.
    names: Vec<String>,
    /// A scanned target has no symbol fact, such as a method of a nested class.
    undeclared: bool,
    /// A scanned target is in another module than the site.
    foreign: bool,
    /// The receiver can hold a value of another type.
    open: bool,
}

#[derive(Default)]
pub(super) struct Links {
    pub(super) candidates: Vec<SourceCallCandidate>,
    targets: HashMap<FactId, Target>,
    covered: HashSet<String>,
    failure: Option<String>,
}

impl Links {
    /// Replace the written targets of calls and attributes by those of Pyrefly.
    pub(super) fn verify(&self, sites: &mut Sites) {
        let mut witnessed = HashSet::new();
        for row in &mut sites.calls {
            let CallFact::Calls(call) = &mut row.data else {
                continue;
            };
            if call.open_name.is_some() && self.decide(&row.id, call) {
                witnessed.insert(row.id.clone());
            }
        }
        sites.direct.retain(|(site, _, _)| witnessed.contains(site));
        for row in &mut sites.references {
            let ReferenceFact::References(reference) = &mut row.data else {
                continue;
            };
            if reference.use_ != Use::Attribute {
                continue;
            }
            let target = self.targets.get(&row.id);
            (reference.status, reference.reason) =
                self.state(target, reference.source_file.as_deref());
            reference.targets = target.map_or_else(Vec::new, |target| target.names.clone());
            reference.candidate_count = i64::try_from(reference.targets.len()).ok();
        }
    }

    /// True when Pyrefly confirms the written binding of the call. The name stays open unless the
    /// target is that binding, in the same module or outside the project.
    fn decide(&self, id: &FactId, call: &mut CallData) -> bool {
        let written = std::mem::take(&mut call.targets);
        let target = self.targets.get(id);
        (call.status, call.reason) = self.state(target, call.source_file.as_deref());
        let confirmed = target.is_some_and(|t| !written.is_empty() && t.names == written);
        if let Some(target) = target {
            if confirmed || !target.foreign {
                call.open_name = None;
            }
            call.targets.clone_from(&target.names);
        }
        call.candidate_count = i64::try_from(call.targets.len()).unwrap_or(i64::MAX);
        if !confirmed {
            call.construction = Nullable::Absent;
            call.result_bindings = None;
        }
        confirmed
    }

    fn state(&self, target: Option<&Target>, file: Option<&str>) -> (Status, Option<String>) {
        if let Some(target) = target {
            if target.names.is_empty() {
                return (Status::Decided, None);
            }
            let names = target.names.join(" or ");
            if target.open {
                let why = format!("the receiver of {names} can hold a value of another type");
                return (Status::PartiallyResolved, Some(why));
            }
            let status = Status::of_candidates(target.names.len(), !target.undeclared);
            return (status, Some(format!("Pyrefly links it to {names}")));
        }
        if file.is_some_and(|file| self.covered.contains(file)) {
            return (
                Status::Unresolved,
                Some("Pyrefly names no target".to_owned()),
            );
        }
        let why = self.failure.as_deref();
        let why = why.unwrap_or("Pyrefly did not cover this file");
        (Status::PartiallyResolved, Some(why.to_owned()))
    }

    fn sort(&mut self) {
        self.candidates.sort_unstable_by(|a, b| {
            (&a.call_id, &a.declaration_id).cmp(&(&b.call_id, &b.declaration_id))
        });
        self.candidates
            .dedup_by(|a, b| a.call_id == b.call_id && a.declaration_id == b.declaration_id);
    }

    /// Keep what `symbol` names for a call without a declaration in FACTS.
    fn add_symbol(&mut self, site: &FactId, symbol: Symbol<'_>, module: &str, outside: bool) {
        if outside {
            self.targets.entry(site.clone()).or_default();
        } else if let Some(name) = symbol.qualified_name() {
            self.add(site, name, symbol.module().as_deref() != Some(module));
            self.targets.entry(site.clone()).or_default().undeclared = true;
        }
    }

    /// Keep what `symbol` names for an attribute: code outside the project or a declared member.
    fn add_attribute(
        &mut self,
        site: &FactId,
        symbol: Symbol<'_>,
        outside: bool,
        members: &HashSet<String>,
    ) {
        if let Some(name) = symbol
            .qualified_name()
            .filter(|name| outside || members.contains(name))
        {
            self.add(site, name, false);
        }
    }

    /// Keep a declared target. False when it contradicts the written binding.
    fn link(
        &mut self,
        (site, call): (&Record<CallFact>, &CallData),
        declaration: &Record<SymbolFact>,
        written: &WrittenBindings<'_>,
        hidden: bool,
    ) -> bool {
        let fields = declaration.payload().fields();
        let (Some(target), Some(target_module), Some(at), Some(from)) = (
            fields.qualified_name,
            fields.module.flatten(),
            declaration.evidence_ids.first(),
            site.evidence_ids.first(),
        ) else {
            return true;
        };
        if !written.agrees(call, target) {
            return false;
        }
        let source_module = call.source_module.as_str();
        self.add(
            site.fact_id(),
            target.to_owned(),
            target_module != source_module,
        );
        if !hidden {
            self.candidates.push(SourceCallCandidate {
                source_module: source_module.to_owned(),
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
        true
    }

    fn add(&mut self, site: &FactId, name: String, foreign: bool) {
        let target = self.targets.entry(site.clone()).or_default();
        target.foreign |= foreign;
        if !target.names.contains(&name) {
            target.names.push(name);
        }
    }
}

pub(super) fn collect<'a>(
    pending: Result<Run, String>,
    modules: &'a [Module],
    calls: &CallIndex<'_>,
    symbols: impl Iterator<Item = &'a Record<SymbolFact>> + Clone,
    written: &WrittenBindings<'_>,
    coverage: &mut Coverage,
) -> Links {
    let index = match pending.and_then(Run::finish) {
        Ok(index) => index,
        Err(why) => {
            coverage
                .source_call_limitations
                .push(format!("Python call navigation: {why}"));
            return Links {
                failure: Some(why),
                ..Links::default()
            };
        }
    };
    let written_calls = written_calls(modules);
    let documents = selected_documents(&index, modules, &written_calls, coverage);
    let limits = &mut coverage.source_call_limitations;
    let members = member_names(symbols.clone());
    let declarations = declarations(modules, symbols);
    let targets = last_anchors(&documents, &declarations);
    let mut unrecorded = Vec::new();
    let external: HashSet<_> = index.external_symbols().collect();
    let attributes = calls.sites.attributes();
    let mut links = Links {
        covered: documents
            .iter()
            .filter(|(_, doc)| !doc.is_empty())
            .map(|(module, _)| module.rel.clone())
            .collect(),
        ..Links::default()
    };
    let references = documents.iter().flat_map(|(module, doc)| {
        doc.occurrences()
            .map(move |occurrence| (*module, occurrence))
    });
    for (module, occurrence) in references {
        let Some(key) = anchor(module, &occurrence) else {
            continue;
        };
        let outside = external.contains(&occurrence.symbol);
        if let Some(reference) = attributes.get(&key) {
            links.add_attribute(reference.fact_id(), occurrence.symbol, outside, &members);
        }
        if !written_calls.contains(&key) {
            continue;
        }
        let declarations = targets.get(&occurrence.symbol);
        let site = calls.by_callee.get(&key).copied();
        let call = site.flatten().and_then(|row| match row.payload() {
            CallFact::Calls(call) => Some((row, call)),
            _ => None,
        });
        // A null caller is a body that the inventory of this run does not hold.
        let hidden = call.map_or(site.is_none(), |(_, call)| {
            call.source_definition_id == Nullable::Null
        });
        if declarations.is_some_and(|rows| hidden || rows.iter().any(Option::is_none)) {
            unrecorded.push((module.rel.as_str(), occurrence.line + 1, key.1));
        }
        let Some((site, call)) = call else {
            continue;
        };
        let undeclared = declarations.map_or(occurrence.symbol.is_callable(), |rows| {
            rows.iter().any(Option::is_none)
        });
        if undeclared {
            links.add_symbol(site.fact_id(), occurrence.symbol, &module.name, outside);
        }
        for declaration in declarations.into_iter().flatten().flatten() {
            if !links.link((site, call), declaration, written, hidden) {
                limits.push(format!(
                    "{}:{}: Pyrefly and the written binding name different declarations",
                    module.rel,
                    occurrence.line + 1
                ));
            }
        }
    }
    for key in receivers::open_members(&documents) {
        let call = calls.by_callee.get(&key).copied().flatten();
        let sites = call.map(Record::fact_id).into_iter();
        for site in sites.chain(attributes.get(&key).map(|row| row.fact_id())) {
            if let Some(target) = links.targets.get_mut(site) {
                target.open = true;
            }
        }
    }
    links.sort();
    unrecorded.sort_unstable();
    unrecorded.dedup();
    if let Some((file, line, _)) = unrecorded.first() {
        limits.push(format!(
            "{file}:{line}: the call or its definition has no record in this scan; {} such calls have no link",
            unrecorded.len()
        ));
    }
    limits.sort_unstable();
    limits.dedup();
    links
}

fn member_names<'a>(symbols: impl Iterator<Item = &'a Record<SymbolFact>>) -> HashSet<String> {
    let mut names = HashSet::new();
    for row in symbols {
        if let Some(name) = row.payload().fields().qualified_name {
            names.insert(name.to_owned());
        }
        if let SymbolFact::Class(class) = row.payload() {
            names.extend(
                class
                    .attribute_declarations
                    .iter()
                    .map(|attribute| format!("{}.{}", class.qualified_name, attribute.name)),
            );
        }
    }
    names
}

fn written_calls(modules: &[Module]) -> HashSet<Anchor<'_>> {
    let mut found = HashSet::new();
    for module in modules {
        any_over_body(&module.tree.body, |expr| {
            if let Expr::Call(call) = expr {
                found.extend(callee_range(call).map(|callee| place(&module.rel, callee)));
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
    written_calls: &HashSet<Anchor<'_>>,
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
    let unseen: HashSet<_> = written_calls
        .iter()
        .map(|(file, _, _)| *file)
        .filter(|file| empty.contains(file))
        .collect();
    coverage.source_call_limitations.extend(
        unseen
            .into_iter()
            .map(|file| format!("{file}: Pyrefly reported no occurrences for written calls")),
    );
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
