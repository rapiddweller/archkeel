// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `external_dependency_scope` and `complete_external_scope`: the rules over the external
//! targets of the resolved imports (slice S2).
//!
//! Reference engine: `check/evaluation/rules.py` `_external_dependency_violations` and
//! `_external_completeness_violations` (the violations), and `_rule_evaluation_facts_for_rule`
//! (the receipt: every module for `external_dependency_scope`, the modules of `source` for
//! `complete_external_scope`). An import with an external package matches a dependency by the
//! package name; any other import matches it by the scope of its target module. `observable.rs`
//! compares the names, and an import that can hide a use of the dependency holds the rule (#3088).
//!
//! A name is no identity across languages (#3055). An import names a library of the ecosystem of
//! the language of its module (`Graph::library`). A rule that names an ecosystem names one library.
//! A rule without one reads the ecosystem of its source modules. It is definite when the project
//! uses the name in at most one ecosystem, and the sources have one ecosystem or include that one.
//! An open rule reads the name in each ecosystem that uses it (owner condition (b)): never PASS;
//! FAIL when one reading has a violation; UNKNOWN when none has. It declares no import.

use std::collections::{BTreeSet, HashSet};

use archkeel_contract::{ExternalDependencyScope, Rule, SourceRule};
use archkeel_facts::language::Ecosystem;
use archkeel_model::{
    in_scope, Cause, Import, Library, Model, NameUse, Reason, Resolved, UnnamedEcosystem,
};

use crate::observable::{Open, Relation, Target};
use crate::selection::{unused_by_module, UnusedAllowance};
use crate::violation::{Check, Violation};

/// The dependency of an `external_dependency_scope` rule, the package ecosystems of its sources and
/// the ecosystems in which the project uses its name.
struct Named<'a> {
    dependency: &'a str,
    /// The ecosystem that the rule names. Only a library of exactly this ecosystem matches.
    named: Option<Ecosystem>,
    /// Empty when no source module has a language: then any ecosystem can be meant.
    sources: Vec<Ecosystem>,
    /// One use in each ecosystem that uses this name: an import, or an unresolved import of it.
    seen: Vec<Seen<'a>>,
    /// The imports that name the dependency, in any ecosystem: read once for the rule.
    candidates: Vec<&'a Import>,
    /// The imports through which a source can use the dependency without its name.
    possible: Vec<(&'a Import, Open)>,
}

/// The first use of a name in one package ecosystem: the ecosystem of its library (a standard
/// library shows as such), the importing module and the evidence of the import.
struct Seen<'a> {
    ecosystem: Ecosystem,
    module: &'a str,
    evidence: Option<&'a str>,
}

fn add(ecosystems: &mut Vec<Ecosystem>, found: Option<Ecosystem>) {
    if let Some(ecosystem) = found.filter(|found| !ecosystems.contains(found)) {
        ecosystems.push(ecosystem);
    }
}

fn add_seen<'a>(
    seen: &mut Vec<Seen<'a>>,
    found: Option<Ecosystem>,
    module: &'a str,
    evidence: Option<&'a str>,
) {
    if let Some(ecosystem) = found.filter(|found| {
        seen.iter()
            .all(|one| one.ecosystem.family() != found.family())
    }) {
        seen.push(Seen {
            ecosystem,
            module,
            evidence,
        });
    }
}

impl<'a> Named<'a> {
    fn of(model: &'a Model, rule: &'a ExternalDependencyScope) -> Self {
        let graph = model.graph();
        let source = |module: &str| {
            rule.allowed_sources()
                .iter()
                .any(|allowed| in_scope(module, allowed.as_text()))
                || rule
                    .exact_sources()
                    .iter()
                    .any(|exact| exact.as_text() == module)
        };
        let dependency = rule.dependency().as_text();
        let mut sources = Vec::new();
        for (_, module) in graph.module_rows().filter(|(_, m)| source(m.name())) {
            add(&mut sources, graph.ecosystem_of(module.name()));
        }
        let mut seen = Vec::new();
        let (mut candidates, mut possible) = (Vec::new(), Vec::new());
        for import in graph.imports() {
            match relation(import, dependency) {
                Relation::Inside => candidates.push(import),
                Relation::Possible(open) => possible.push((import, open)),
                Relation::Apart => {}
            }
        }
        // A typed package of exactly this name is no part of a package with a shorter name. It says
        // nothing about a package of another ecosystem (#3055).
        let mut typed = Vec::new();
        for import in (candidates.iter()).filter(|i| matches!(i.resolved(), Resolved::External(_)))
        {
            add(&mut typed, family_of(model, import));
        }
        possible.retain(|(import, open)| {
            *open != Open::EndsAbove
                || family_of(model, import).is_none_or(|family| !typed.contains(&family))
        });
        for import in &candidates {
            let ecosystem = library_of(model, import).map(|library| library.ecosystem());
            let evidence = import.evidence().first().map(String::as_str);
            add_seen(&mut seen, ecosystem, import.source_module(), evidence);
        }
        // An unresolved import of the name: the name can exist in that part.
        for unresolved in graph.unresolved_imports() {
            if root_of(&unresolved.target) == dependency {
                let evidence = unresolved.evidence.first().map(String::as_str);
                let family = graph.ecosystem_of(&unresolved.source);
                add_seen(&mut seen, family, &unresolved.source, evidence);
            }
        }
        Self {
            dependency,
            named: *rule.ecosystem(),
            sources,
            seen,
            candidates,
            possible,
        }
    }

    /// True when the rule names one library: it names the ecosystem, or the project uses the name
    /// in at most one ecosystem and the sources have at most one ecosystem or include that one.
    /// Each other reading of the name then has no use. Sources without a language name
    /// no ecosystem, so only the uses can make the name ambiguous. An ambiguous rule (owner
    /// condition (b)): never PASS; FAIL when one reading has a violation; UNKNOWN when none has.
    fn definite(&self) -> bool {
        let sourced = |family: Ecosystem| self.sources.iter().any(|s| s.family() == family);
        self.named.is_some()
            || match self.seen.as_slice() {
                [] => self.sources.len() <= 1,
                [one] => self.sources.len() <= 1 || sourced(one.ecosystem.family()),
                _ => false,
            }
    }

    /// True when the rule can read a library of the package ecosystem `family`.
    fn reads(&self, family: Ecosystem) -> bool {
        match self.named {
            Some(named) => named.family() == family,
            None => self.sources.is_empty() || self.sources.contains(&family),
        }
    }

    fn admits(&self, library: &Library) -> bool {
        match self.named {
            Some(named) => library.ecosystem() == named,
            None => self.reads(library.ecosystem().family()),
        }
    }

    /// True when the import names this dependency in the ecosystem of the sources of the rule.
    fn names(&self, model: &Model, import: &Import) -> bool {
        relation(import, self.dependency) == Relation::Inside
            && library_of(model, import).is_some_and(|library| self.admits(&library))
    }

    /// The imports that can hide a use of a library that the rule reads. A rule without an ecosystem
    /// can mean the library of each ecosystem (owner condition (b)).
    fn open_imports(&self, model: &Model) -> Vec<(&'a Import, Open)> {
        let reads = |import: &Import, open: Open| {
            let library = match open {
                Open::EndsAbove | Open::BindsAbove => library_of(model, import),
                Open::TakenName | Open::NamesAbsent => builtin_of(model, import, self.dependency),
            };
            library.is_some_and(|library| self.named.is_none() || self.admits(&library))
        };
        // An import of the package of this name can load the built-in module that the rule means.
        let taken = (self.candidates.iter())
            .filter(|import| *import.resolved() != Resolved::Builtin && !self.names(model, import))
            .map(|import| (*import, Open::TakenName));
        (self.possible.iter().copied())
            .chain(taken)
            .filter(|(import, open)| reads(import, *open))
            .collect()
    }

    /// True when an open rule can mean the library of the import: in one of its readings.
    fn may_name(&self, model: &Model, import: &Import) -> bool {
        relation(import, self.dependency) == Relation::Inside
            && library_of(model, import).is_some_and(|library| {
                let family = library.ecosystem().family();
                self.admits(&library)
                    || self.seen.iter().any(|one| one.ecosystem.family() == family)
            })
    }

    /// The ecosystems of the uses of an open name: a finding of this rule is in one of them.
    fn readings(&self) -> Vec<Ecosystem> {
        if self.definite() {
            return Vec::new();
        }
        self.seen.iter().map(|one| one.ecosystem).collect()
    }

    fn hold(&self, model: &Model) -> Option<Reason> {
        (!self.definite()).then(|| self.unnamed(model))
    }

    /// The reason of an open rule: the ecosystems of its sources and where the project uses the name.
    fn unnamed(&self, model: &Model) -> Reason {
        let file = |module: &str| {
            model
                .graph()
                .module_rows()
                .find(|(_, row)| row.name() == module)
                .map_or(module.to_owned(), |(_, row)| row.file().to_owned())
        };
        let uses = self
            .seen
            .iter()
            .map(|one| NameUse::new(one.ecosystem, &file(one.module), one.evidence.unwrap_or("")))
            .collect();
        let unnamed = UnnamedEcosystem::new(self.dependency, self.sources.clone(), uses);
        Cause::EcosystemUnnamed(Box::new(unnamed)).into()
    }
}

/// True when the written target of the import is the name: the package, or the module scope.
fn text_names(import: &Import, dependency: &str) -> bool {
    match import.resolved() {
        Resolved::External(package) => package == dependency,
        Resolved::Local | Resolved::Builtin => in_scope(import.target_module(), dependency),
    }
}

/// How the import relates to the dependency, in any ecosystem.
fn relation(import: &Import, dependency: &str) -> Relation {
    if text_names(import, dependency) {
        return Relation::Inside;
    }
    Target::library(dependency, import).relation(import)
}

/// The built-in module whose name the import writes, or `dependency` when the evidence does not
/// state the written names: the import can load each built-in module.
fn builtin_of(model: &Model, import: &Import, dependency: &str) -> Option<Library> {
    let name = match import.builtin_names() {
        Some(names) => names.first()?,
        None => dependency,
    };
    model
        .graph()
        .library(import.source_module(), name, &Resolved::Builtin)
}

/// The library that the import names, read in the part of its module.
fn library_of(model: &Model, import: &Import) -> Option<Library> {
    let name = match import.resolved() {
        Resolved::External(package) => package.as_str(),
        Resolved::Local | Resolved::Builtin => root_of(import.target_module()),
    };
    model
        .graph()
        .library(import.source_module(), name, import.resolved())
}

/// The package ecosystem of the library that the import names.
fn family_of(model: &Model, import: &Import) -> Option<Ecosystem> {
    library_of(model, import).map(|library| library.ecosystem().family())
}

fn named_by<'m>(model: &Model, named: &Named<'m>) -> Vec<&'m Import> {
    (named.candidates.iter().copied())
        .filter(|import| named.names(model, import))
        .collect()
}

/// A typo in the dependency name must not prove absence (AD-1048).
pub(crate) fn dependency_named(
    model: &Model,
    rule: &ExternalDependencyScope,
) -> Result<(), Reason> {
    let named = Named::of(model, rule);
    let graph = model.graph();
    // A named ecosystem that no module can import is no typo of the name: the rule has no subject.
    if let Some(ecosystem) = named.named {
        let family = Some(ecosystem.family());
        if !graph
            .module_rows()
            .any(|(_, m)| graph.ecosystem_of(m.name()) == family)
        {
            return Err(
                Cause::Receipt("no module can import a library of the named ecosystem").into(),
            );
        }
    }
    if !(named.candidates.iter()).any(|import| named.names(model, import)) {
        // Only another ecosystem uses the name: the hold names the field that makes the rule exact.
        let elsewhere = (named.seen.iter()).any(|one| !named.reads(one.ecosystem.family()));
        if named.named.is_none() && elsewhere {
            return Err(named.unnamed(model));
        }
        return Err(Cause::Receipt("the named package matches no import").into());
    }
    Ok(())
}

/// The violations of an `external_dependency_scope` rule, and the holds for uses that the evidence
/// leaves open. `scope_order` places these holds after the holds on the evidence itself.
pub(crate) fn dependency_scope(
    id: &str,
    rule: &ExternalDependencyScope,
    model: &Model,
) -> (Check, Vec<Reason>, Vec<UnusedAllowance>) {
    let named = Named::of(model, rule);
    let allowed = |source: &str| {
        rule.allowed_sources()
            .iter()
            .any(|allowed| in_scope(source, allowed.as_text()))
            || rule
                .exact_sources()
                .iter()
                .any(|exact| exact.as_text() == source)
    };
    // An open rule reads each ecosystem that the name can mean (owner condition (b), reading (i)).
    let imports: Vec<&Import> = if named.definite() {
        named_by(model, &named)
    } else {
        model
            .graph()
            .imports()
            .iter()
            .filter(|import| named.may_name(model, import))
            .collect()
    };
    let mut violations: Vec<Violation> = imports
        .iter()
        .filter(|import| !allowed(import.source_module()))
        .map(|import| Violation::outside_scope(id, named.dependency, import, named.readings()))
        .collect();
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    violations.dedup_by(|a, b| a.id() == b.id());
    let open = named.open_imports(model);
    // An allowance for a source that can use the dependency protects something.
    let modules: Vec<_> = (imports.into_iter())
        .chain(open.iter().map(|(import, _)| *import))
        .map(Import::source_module)
        .collect();
    let unused = unused_by_module(rule.allowed_sources(), rule.exact_sources(), &modules)
        .filter(|item| !crate::dependency_match::unresolved(model, &item.entry))
        .collect();
    let outside: BTreeSet<Open> = (open.iter())
        .filter(|(import, _)| !allowed(import.source_module()))
        .map(|(_, open)| *open)
        .collect();
    let holds = named.hold(model).into_iter().collect();
    let open = outside.into_iter().map(Open::reason).collect();
    (Check { violations, holds }, open, unused)
}

/// The violations of a `complete_external_scope` rule.
pub(crate) fn complete_scope(id: &str, rule: &SourceRule, model: &Model) -> Check {
    let source = rule.source().as_text();
    let declared: Vec<Named<'_>> = crate::selection::binding_written(model.contract())
        .filter_map(|rule| match rule {
            Rule::ExternalDependencyScope(rule) => Some(Named::of(model, rule)),
            _ => None,
        })
        .collect();
    let internal: HashSet<&str> = model
        .graph()
        .module_rows()
        .map(|(_, module)| root_of(module.name()))
        .collect();
    let mut violations: Vec<Violation> = Vec::new();
    let mut open: Vec<&Named<'_>> = Vec::new();
    for import in model.graph().imports() {
        // A mount reads the imports of its domain; the internal roots stay those of every module.
        if import.relative() || !in_scope(import.source_module(), source) {
            continue;
        }
        let root = match import.resolved() {
            Resolved::External(package) => package.as_str(),
            Resolved::Builtin => continue,
            Resolved::Local => {
                let root = root_of(import.target_module());
                if internal.contains(root) {
                    continue;
                }
                root
            }
        };
        if library_of(model, import).is_some_and(|library| library.standard()) {
            continue;
        }
        // The imported name does not declare a library: `cloud` of `from google import cloud` can be
        // a function of `google`, not the library `google.cloud`.
        let declares = |named: &&Named<'_>| {
            named.definite() && text_names(import, named.dependency) && named.names(model, import)
        };
        if declared.iter().any(|named| declares(&named)) {
            continue;
        }
        // An open rule can mean this library: declared in one reading, not in another. The reading
        // that does not declare it has a violation (owner condition (b)), and the reason stays.
        let open_rule = declared.iter().find(|named| {
            !named.definite()
                && text_names(import, named.dependency)
                && named.may_name(model, import)
        });
        let readings = open_rule.map(|named| named.readings()).unwrap_or_default();
        open.extend(open_rule);
        violations.push(Violation::undeclared(id, source, root, import, readings));
    }
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    violations.dedup_by(|a, b| a.id() == b.id());
    open.sort_by_key(|named| named.dependency);
    open.dedup_by_key(|named| named.dependency);
    let holds = open.into_iter().map(|named| named.unnamed(model)).collect();
    Check { violations, holds }
}

/// The first segment of a dotted name.
fn root_of(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}
