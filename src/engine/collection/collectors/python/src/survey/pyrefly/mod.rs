// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Pyrefly occurrences to written Python calls and declarations.

mod bases;
mod classes;
mod run;
mod scip;
mod types;

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallData, ReferenceData};
use archkeel_facts::envelope::{Coverage, SourceCallCandidate};
use archkeel_facts::ids::FactId;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{FactData, Record, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use self::bases::WrittenBases;
use self::classes::ClassMembers;
use self::scip::{anchor, Anchor, Document, Index, Symbol};
use super::declared::found::{callee_range, place, CallIndex, Sites};
use super::declared::Site;
use crate::claims::{WrittenBindings, PYREFLY_PRODUCER};
use crate::module::definition::Def;
use crate::module::Module;

pub(super) use run::start;
#[cfg(test)]
pub(crate) use run::STARTS;
use run::{Run, TypeReport};
use types::{member_sites, Target, Types};

/// `None` marks a written definition without a record in this scan.
type DeclarationIndex<'a> = HashMap<Anchor<'a>, Option<&'a Record<SymbolFact>>>;

/// The places of the items of modules and classes, and the names of the library modules.
type Named<'b, 'a> = (&'b HashSet<Anchor<'a>>, &'b HashMap<Anchor<'a>, String>);

#[derive(Default)]
pub(super) struct Links {
    pub(super) candidates: Vec<SourceCallCandidate>,
    targets: HashMap<FactId, Target>,
    covered: HashSet<String>,
    failure: Option<String>,
    /// The members that the type report lists, by the name of the class.
    pub(in crate::survey) members: ClassMembers,
    /// Why there is no type report.
    untyped: Option<String>,
}

impl Links {
    /// Replace the written targets of calls and attributes by those of Pyrefly.
    pub(super) fn verify(&self, sites: &mut Sites) {
        let mut witnessed = HashSet::new();
        let outside = std::mem::take(&mut sites.outside);
        for (file, site) in sites.calls_mut() {
            if site.data.open_name.is_some() && self.decide(file, site) {
                witnessed.insert(site.id.clone());
            }
            // Pyrefly skips the branches of other platforms. The written import names the member.
            let target = self.targets.get(&site.id);
            let skipped = target.is_none_or(|target| target.open_member.is_some());
            let skipped = skipped && self.covered.contains(file);
            if let Some(name) = outside.get(&site.id).filter(|_| skipped) {
                site.data.open_name = None;
                site.data.open_member = None;
                site.data.status = Status::Decided;
                site.data.reason = Some(format!("the written import names {name}"));
            }
        }
        sites.direct.retain(|(site, _, _)| witnessed.contains(site));
        sites.change_attributes(|file, site| {
            let target = self.targets.get(&site.id);
            let reference = &mut site.data;
            (reference.status, reference.reason) = self.state(target, file);
            reference.targets = target.map_or_else(Vec::new, |target| target.names.clone());
            if let Some(target) = target {
                reference.open_member.clone_from(&target.open_member);
            }
            reference.candidate_count = i64::try_from(reference.targets.len()).ok();
        });
    }

    /// True when Pyrefly confirms the written binding of the call. The name stays open unless the
    /// target is that binding, in the same module or outside the project.
    fn decide(&self, file: &str, site: &mut Site<CallData>) -> bool {
        let call = &mut site.data;
        let written = std::mem::take(&mut call.targets);
        let target = self.targets.get(&site.id);
        (call.status, call.reason) = self.state(target, file);
        let confirmed = target.is_some_and(|t| !written.is_empty() && t.names == written);
        if let Some(target) = target {
            if confirmed || !(target.foreign || target.open_member.is_some()) {
                call.open_name = None;
            }
            call.targets.clone_from(&target.names);
            call.open_member.clone_from(&target.open_member);
        }
        call.candidate_count = i64::try_from(call.targets.len()).unwrap_or(i64::MAX);
        if !confirmed {
            call.construction = Nullable::Absent;
            call.result_bindings = None;
        }
        confirmed
    }

    fn state(&self, target: Option<&Target>, file: &str) -> (Status, Option<String>) {
        if let Some(target) = target {
            if let Some(member) = &target.open_member {
                let why = self.untyped.as_deref();
                let why = why.unwrap_or("Pyrefly does not know each class of the value");
                return (Status::Unresolved, Some(format!("`{member}`: {why}")));
            }
            if target.names.is_empty() {
                return (Status::Decided, None);
            }
            // Each name is a target. Pyrefly leaves out no other class of the value.
            let why = format!("Pyrefly links it to {}", target.names.join(" or "));
            return (Status::Resolved, Some(why));
        }
        if self.covered.contains(file) {
            return (
                Status::Unresolved,
                Some("Pyrefly names no target".to_owned()),
            );
        }
        let why = self.failure.as_deref();
        let why = why.unwrap_or("Pyrefly did not cover this file");
        (Status::PartiallyResolved, Some(why.to_owned()))
    }

    /// Replace the named member by the member of each class that the value can have.
    fn type_members<'a>(
        &mut self,
        report: TypeReport,
        modules: &'a [Module],
        (plain, libraries): Named<'_, 'a>,
        mut bases: WrittenBases<'a>,
        calls: &'a CallIndex<'_>,
        attributes: &HashMap<Anchor<'a>, &Site<ReferenceData>>,
    ) {
        // An item of a module or a class needs no type of a value.
        let sites = member_sites(modules).into_iter();
        let sites = sites.filter(|site| !plain.contains(&site.member));
        let (items, sites): (Vec<_>, Vec<_>) =
            sites.partition(|site| libraries.contains_key(&site.value));
        // Pyrefly writes no link for an item in a condition that it decides for its platform, for
        // example `os.name`. The item is outside the project, because its module is.
        for site in items {
            let name = format!("{}.{}", libraries[&site.value], site.name);
            bases.resolve(&name, site.read);
            if let Some(read) = attributes.get(&site.member) {
                self.add(&read.id, name, false);
            }
        }
        bases.read(modules);
        let types = report.read(modules, &sites, &bases).unwrap_or_else(|why| {
            self.untyped = Some(why);
            Types::default()
        });
        for site in &sites {
            let members = types.members(site);
            let target = |module| match &members {
                Some(members) => Target::of(members, module),
                None => Target {
                    open_member: Some(site.name.clone()),
                    ..Target::default()
                },
            };
            let call = calls.by_callee.get(&site.member).copied().flatten();
            if let Some(call) = call {
                let module = Some(call.data.source_module.as_str());
                self.targets.insert(call.id.clone(), target(module));
            }
            if let Some(read) = attributes.get(&site.member) {
                self.targets.insert(read.id.clone(), target(None));
            }
        }
        self.members = types.into_members();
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
        }
    }

    /// Keep a declared target. False when it contradicts the written binding.
    fn link(
        &mut self,
        site: &Site<CallData>,
        declaration: &Record<SymbolFact>,
        written: &WrittenBindings<'_>,
        hidden: bool,
    ) -> bool {
        let fields = declaration.payload().fields();
        let (Some(target), Some(target_module), Some(at)) = (
            fields.qualified_name,
            fields.module.flatten(),
            declaration.evidence_ids.first(),
        ) else {
            return true;
        };
        if !written.agrees(&site.data, target) {
            return false;
        }
        let call = &site.data;
        let source_module = call.source_module.as_str();
        self.add(&site.id, target.to_owned(), target_module != source_module);
        if !hidden {
            self.candidates.push(SourceCallCandidate {
                source_module: source_module.to_owned(),
                target_module: target_module.to_owned(),
                target: target.to_owned(),
                expression: call.expression.clone(),
                call_evidence: site.evidence.clone(),
                declaration_evidence: at.clone(),
                call_id: site.id.clone(),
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
        if let Err(place) = target.names.binary_search(&name) {
            target.names.insert(place, name);
        }
    }
}

pub(super) fn collect<'a>(
    pending: Result<Run, String>,
    modules: &'a [Module],
    calls: &CallIndex<'_>,
    symbols: impl Iterator<Item = &'a Record<SymbolFact>>,
    written: &WrittenBindings<'_>,
    coverage: &mut Coverage,
) -> Links {
    let (index, report) = match pending.and_then(Run::finish) {
        Ok(found) => found,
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
    let declarations = declarations(modules, symbols);
    let targets = last_anchors(&documents, &declarations);
    let mut unrecorded = Vec::new();
    let mut plain = HashSet::new();
    let mut libraries = HashMap::new();
    let external: HashSet<_> = index.external_symbols().collect();
    let mut bases = WrittenBases::default();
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
        if !occurrence.symbol.is_member() {
            plain.insert(key);
        }
        if outside {
            libraries.extend(occurrence.symbol.as_module().map(|name| (key, name)));
            bases.resolve(&occurrence.symbol.qualified_name().unwrap_or_default(), key);
        }
        if let Some(reference) = attributes.get(&key) {
            if let Some(name) = occurrence.symbol.qualified_name() {
                links.add(&reference.id, name, false);
            }
        }
        if !written_calls.contains(&key) {
            continue;
        }
        let declarations = targets.get(&occurrence.symbol);
        let site = calls.by_callee.get(&key).copied();
        let call = site.flatten();
        // A null caller is a body that the inventory of this run does not hold.
        let hidden = call.map_or(site.is_none(), |call| {
            call.data.source_definition_id == Nullable::Null
        });
        if declarations.is_some_and(|rows| hidden || rows.iter().any(Option::is_none)) {
            unrecorded.push((module.rel.as_str(), occurrence.line + 1, key.1));
        }
        let Some(site) = call else {
            continue;
        };
        let undeclared = declarations.map_or(occurrence.symbol.is_callable(), |rows| {
            rows.iter().any(Option::is_none)
        });
        if undeclared {
            links.add_symbol(&site.id, occurrence.symbol, &module.name, outside);
        }
        for declaration in declarations.into_iter().flatten().flatten() {
            if !links.link(site, declaration, written, hidden) {
                limits.push(format!(
                    "{}:{}: Pyrefly and the written binding name different declarations",
                    module.rel,
                    occurrence.line + 1
                ));
            }
        }
    }
    if let Some(report) = report {
        let named = (&plain, &libraries);
        links.type_members(report, modules, named, bases, calls, &attributes);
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
