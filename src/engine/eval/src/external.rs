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
//! package name; any other import matches it by the scope of its target module.
//!
//! A name is no identity across languages (#3055). An import names a library of the ecosystem of
//! the language of its module (`Graph::library`). A rule names only a package; its ecosystem is
//! that of the languages of its source modules. Sources of no or several ecosystems keep the rule
//! open: a finding of any of them still fails it, but its absence proves nothing.

use std::collections::HashSet;

use archkeel_contract::{ExternalDependencyScope, Rule, SourceRule};
use archkeel_facts::language::Ecosystem;
use archkeel_model::{in_scope, Cause, Import, Library, Model, Reason, Resolved};

use crate::selection::{unused_by_module, UnusedAllowance};
use crate::violation::{Check, Violation};

/// The dependency of an `external_dependency_scope` rule and the package ecosystems of its sources.
struct Named<'r> {
    dependency: &'r str,
    /// Empty when no source module has a language: then any ecosystem can be meant.
    ecosystems: Vec<Ecosystem>,
}

impl<'r> Named<'r> {
    fn of(model: &Model, rule: &'r ExternalDependencyScope) -> Self {
        let source = |module: &str| {
            rule.allowed_sources()
                .iter()
                .any(|allowed| in_scope(module, allowed.as_text()))
                || rule
                    .exact_sources()
                    .iter()
                    .any(|exact| exact.as_text() == module)
        };
        let mut ecosystems = Vec::new();
        for (_, module) in model.graph().module_rows() {
            let ecosystem = source(module.name())
                .then(|| model.graph().ecosystem_of(module.name()))
                .flatten();
            if let Some(ecosystem) = ecosystem.filter(|found| !ecosystems.contains(found)) {
                ecosystems.push(ecosystem);
            }
        }
        Self {
            dependency: rule.dependency().as_text(),
            ecosystems,
        }
    }

    /// True when the sources name one package ecosystem: the rule then names one library.
    fn single(&self) -> bool {
        self.ecosystems.len() == 1
    }

    fn admits(&self, library: &Library) -> bool {
        let family = library.ecosystem().family();
        self.ecosystems.is_empty() || self.ecosystems.contains(&family)
    }

    /// True when the import names this dependency: by its text, then by the ecosystem of its library.
    fn names(&self, model: &Model, import: &Import) -> bool {
        let text = match import.resolved() {
            Resolved::External(package) => package == self.dependency,
            Resolved::Local | Resolved::Builtin => {
                in_scope(import.target_module(), self.dependency)
            }
        };
        text && library_of(model, import).is_some_and(|library| self.admits(&library))
    }

    fn hold(&self) -> Option<Reason> {
        (!self.single()).then(|| {
            Cause::Receipt("the sources of the rule do not name one package ecosystem").into()
        })
    }
}

/// The library that the import names, read in the part of its module.
fn library_of(model: &Model, import: &Import) -> Option<Library> {
    let name = match import.resolved() {
        Resolved::External(package) => package.as_str(),
        Resolved::Local | Resolved::Builtin => root_of(import.target_module()),
    };
    model.graph().library(import.source_module(), name)
}

fn named_by<'m>(model: &'m Model, named: &Named<'_>) -> Vec<&'m Import> {
    model
        .graph()
        .imports()
        .iter()
        .filter(|import| named.names(model, import))
        .collect()
}

/// A typo in the dependency name must not prove absence (AD-1048).
pub(crate) fn dependency_named(
    model: &Model,
    rule: &ExternalDependencyScope,
) -> Result<(), Reason> {
    let named = Named::of(model, rule);
    let imports = model.graph().imports();
    imports
        .iter()
        .any(|import| named.names(model, import))
        .then_some(())
        .ok_or_else(|| Cause::Receipt("the named package matches no import").into())
}

/// The violations of an `external_dependency_scope` rule.
pub(crate) fn dependency_scope(
    id: &str,
    rule: &ExternalDependencyScope,
    model: &Model,
) -> (Check, Vec<UnusedAllowance>) {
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
    let imports = named_by(model, &named);
    let mut violations: Vec<Violation> = imports
        .iter()
        .filter(|import| !allowed(import.source_module()))
        .map(|import| Violation::outside_scope(id, named.dependency, import))
        .collect();
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    violations.dedup_by(|a, b| a.id() == b.id());
    let modules: Vec<_> = imports.into_iter().map(Import::source_module).collect();
    let unused = unused_by_module(rule.allowed_sources(), rule.exact_sources(), &modules)
        .filter(|item| !crate::dependency_match::unresolved(model, &item.entry))
        .collect();
    let holds = named.hold().into_iter().collect();
    (Check { violations, holds }, unused)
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
    let mut open = false;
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
        let mut by = declared.iter().filter(|named| named.names(model, import));
        match by.clone().any(Named::single) {
            true => continue,
            // Only a rule without one ecosystem names it: declared in one reading, not in another.
            false if by.next().is_some() => open = true,
            false => violations.push(Violation::undeclared(id, source, root, import)),
        }
    }
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    violations.dedup_by(|a, b| a.id() == b.id());
    let holds = open
        .then(|| {
            Cause::Receipt("an import is declared only by a rule without one package ecosystem")
                .into()
        })
        .into_iter()
        .collect();
    Check { violations, holds }
}

/// The first segment of a dotted name.
fn root_of(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}
