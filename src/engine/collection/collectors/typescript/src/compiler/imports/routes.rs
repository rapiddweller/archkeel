// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Trace export identities through compiler-proven links and written re-exports.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use tsrs_ast::{
    Kind, Node, SourceFile, Symbol, SymbolFlags, get_source_file_of_node, is_string_literal_like,
};
use tsrs_checker::Checker;
use tsrs_core::P;
use tsrs_vfs::FS;

use crate::compiler::inputs::relative;
use crate::compiler::project::Project;

use super::resolution::{in_project, installed};
use crate::imports::Hop;

struct Module {
    exports: BTreeMap<&'static str, P<Symbol>>,
    stars: Vec<P<Node>>,
}

#[derive(Clone, Default)]
pub(super) struct Route {
    pub hops: Vec<Hop>,
    pub complete: bool,
}

pub(in crate::compiler) struct Routes<'a, 'p> {
    project: &'a Project<'p>,
    modules: HashMap<P<SourceFile>, Option<Rc<Module>>>,
    routes: HashMap<(P<SourceFile>, &'static str), Route>,
    namespaces: HashMap<P<SourceFile>, bool>,
}

impl<'a, 'p> Routes<'a, 'p> {
    pub(in crate::compiler) fn new(project: &'a Project<'p>) -> Self {
        Self {
            project,
            modules: HashMap::new(),
            routes: HashMap::new(),
            namespaces: HashMap::new(),
        }
    }

    fn module(&mut self, checker: &mut Checker, source: P<SourceFile>) -> Option<Rc<Module>> {
        self.modules
            .entry(source)
            .or_insert_with(|| {
                if !self
                    .project
                    .program
                    .get_syntactic_diagnostics(self.project.context, Some(source))
                    .is_empty()
                    || source.statements.nodes().iter().any(|statement| {
                        statement.kind() == Kind::ExportAssignment
                            && statement.as_export_assignment().is_export_equals()
                    })
                {
                    return None;
                }
                let symbol = checker.get_symbol_at_location_exported(source.as_node())?;
                let exports = checker
                    .get_exports_of_module_exported(symbol)
                    .into_iter()
                    .map(|symbol| (symbol.name(), symbol))
                    .collect();
                let stars = source
                    .statements
                    .nodes()
                    .iter()
                    .copied()
                    .filter(|node| node.kind() == Kind::ExportDeclaration)
                    .filter_map(|node| {
                        let export = node.as_export_declaration();
                        export
                            .module_specifier()
                            .filter(|_| export.export_clause().is_none())
                    })
                    .collect();
                Some(Rc::new(Module { exports, stars }))
            })
            .clone()
    }

    fn link(&self, source: P<SourceFile>, literal: P<Node>) -> Link {
        if !is_string_literal_like(literal) || literal.text().is_empty() {
            return Link::Unknown;
        }
        let program = self.project.program;
        let Some(resolved) = program
            .get_resolved_module_from_module_specifier(source, literal)
            .filter(|resolved| resolved.is_resolved())
        else {
            return Link::Unknown;
        };
        let file = resolved.resolved_file_name;
        if resolved.is_external_library_import {
            let actual = self.project.inputs.realpath(file);
            return if installed(&actual) {
                Link::External
            } else {
                Link::Unknown
            };
        }
        if in_project(crate::compiler::inputs::ROOT, file)
            && !self.project.excluded.contains(relative(file))
            && !installed(file)
        {
            return program
                .get_source_file(resolved.resolved_file_name)
                .map_or(Link::Unknown, Link::Local);
        }
        Link::Unknown
    }

    pub(super) fn names(
        &mut self,
        checker: &mut Checker,
        source: P<SourceFile>,
    ) -> Option<Vec<&'static str>> {
        let module = self.module(checker, source)?;
        let complete = match self.namespaces.get(&source) {
            Some(&complete) => complete,
            None => {
                let complete = self.complete_namespace(checker, source);
                self.namespaces.insert(source, complete);
                complete
            }
        };
        complete.then(|| module.exports.keys().copied().collect())
    }

    pub(super) fn usable(&mut self, checker: &mut Checker, source: P<SourceFile>) -> bool {
        self.module(checker, source).is_some()
    }

    fn complete_namespace(&mut self, checker: &mut Checker, source: P<SourceFile>) -> bool {
        let mut seen = HashSet::new();
        let mut pending = vec![source];
        while let Some(current) = pending.pop() {
            if !seen.insert(current) {
                continue;
            }
            let Some(module) = self.module(checker, current) else {
                return false;
            };
            for &star in &module.stars {
                match self.link(current, star) {
                    Link::Local(linked) => pending.push(linked),
                    _ => return false,
                }
            }
        }
        true
    }

    pub(super) fn proven(
        &mut self,
        checker: &mut Checker,
        source: P<SourceFile>,
        name: &'static str,
    ) -> Route {
        if let Some(route) = self.routes.get(&(source, name)) {
            return route.clone();
        }
        let route = self.route(checker, source, name, &mut HashSet::new());
        self.routes.insert((source, name), route.clone());
        route
    }

    fn route(
        &mut self,
        checker: &mut Checker,
        source: P<SourceFile>,
        name: &'static str,
        seen: &mut HashSet<P<SourceFile>>,
    ) -> Route {
        let Some(module) = self.module(checker, source) else {
            return Route::default();
        };
        let Some(&symbol) = module.exports.get(name) else {
            return Route::default();
        };
        if !seen.insert(source) {
            return Route::default();
        }
        let mut own = symbol
            .declarations()
            .iter()
            .copied()
            .filter(|&node| get_source_file_of_node(node) == Some(source))
            .peekable();
        let local = own.peek().is_some();
        let alias =
            own.find(|node| matches!(node.kind(), Kind::ExportSpecifier | Kind::NamespaceExport));
        let mut tail = if let Some(alias) = alias {
            if alias.kind() == Kind::ExportSpecifier {
                self.alias_route(checker, alias, symbol, seen)
            } else {
                Route::default()
            }
        } else if local {
            Route {
                hops: Vec::new(),
                complete: true,
            }
        } else {
            self.star_route(checker, source, &module, (name, symbol), seen)
        };
        seen.remove(&source);
        tail.hops.insert(
            0,
            Hop {
                file: relative(source.file_name()).to_owned(),
                symbol: name.to_owned(),
            },
        );
        tail
    }

    fn alias_route(
        &mut self,
        checker: &mut Checker,
        alias: P<Node>,
        symbol: P<Symbol>,
        seen: &mut HashSet<P<SourceFile>>,
    ) -> Route {
        if !symbol.flags().contains(SymbolFlags::Alias) {
            return Route::default();
        }
        let Some(target) = checker
            .get_immediate_aliased_symbol_exported(symbol)
            .filter(|&symbol| !checker.is_unknown_symbol(symbol))
        else {
            return Route::default();
        };
        let Some((literal, name)) = alias_hop(alias, target) else {
            let owner = get_source_file_of_node(alias);
            let declarations = target.declarations();
            let complete = !target.flags().contains(SymbolFlags::Alias)
                && !declarations.is_empty()
                && owner.is_some()
                && declarations
                    .iter()
                    .all(|&declaration| get_source_file_of_node(declaration) == owner);
            return Route {
                hops: Vec::new(),
                complete,
            };
        };
        let Some(source) = get_source_file_of_node(literal) else {
            return Route::default();
        };
        match self.link(source, literal) {
            Link::Local(linked) => self.route(checker, linked, name, seen),
            Link::External => Route {
                hops: Vec::new(),
                complete: true,
            },
            Link::Unknown => Route::default(),
        }
    }

    fn star_route(
        &mut self,
        checker: &mut Checker,
        source: P<SourceFile>,
        module: &Module,
        symbol: (&'static str, P<Symbol>),
        seen: &mut HashSet<P<SourceFile>>,
    ) -> Route {
        let (name, exported) = symbol;
        let mut best: Option<Route> = None;
        let mut uncertain = false;
        for &star in &module.stars {
            let linked = match self.link(source, star) {
                Link::Local(linked) => self.module(checker, linked).map(|module| (linked, module)),
                _ => None,
            };
            let Some((linked, module)) = linked else {
                uncertain = true;
                continue;
            };
            let Some(candidate) = module.exports.get(name) else {
                continue;
            };
            if *candidate != exported {
                uncertain = true;
                continue;
            }
            let route = self.route(checker, linked, name, seen);
            if route.complete && best.as_ref().is_some_and(|best| best.complete) {
                uncertain = true;
            }
            if best
                .as_ref()
                .is_none_or(|best| route.complete && !best.complete)
            {
                best = Some(route);
            }
        }
        let mut best = best.unwrap_or_default();
        best.complete &= !uncertain;
        best
    }
}

enum Link {
    Local(P<SourceFile>),
    External,
    Unknown,
}

fn alias_hop(alias: P<Node>, target: P<Symbol>) -> Option<(P<Node>, &'static str)> {
    let statement = alias.parent()?.parent()?;
    if statement.kind() == Kind::ExportDeclaration
        && let Some(literal) = statement.module_specifier()
    {
        return Some((literal, alias.property_name_or_name()?.text()));
    }
    let [original] = target.declarations() else {
        return None;
    };
    match original.kind() {
        Kind::ImportSpecifier => {
            let statement = original.parent()?.parent()?.parent()?;
            Some((
                statement.module_specifier()?,
                original.property_name_or_name()?.text(),
            ))
        }
        Kind::ImportClause => Some((original.parent()?.module_specifier()?, "default")),
        _ => None,
    }
}
