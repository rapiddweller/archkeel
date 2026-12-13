// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect the published declarations and explicit aliases of a module.

use tsrs_ast::{Kind, Node, Symbol, SymbolFlags, get_source_file_of_node};
use tsrs_core::P;

use super::{Citation, Declaration, FileDeclarations, in_project, inline_function, unalias};
use crate::{Result, relative};

impl FileDeclarations<'_, '_> {
    pub(super) fn exports(&mut self) -> Result<()> {
        let source = self.source;
        let file = relative(source.file_name());
        let mut starred = false;
        for exported in self.module_exports() {
            let name = exported.name();
            let alias = exported.flags().contains(SymbolFlags::Alias);
            let symbol = unalias(self.checker, exported);
            let nodes = symbol.declarations();
            let at_file = || {
                Some(Citation::Line {
                    file: file.to_owned(),
                    line: 1,
                })
            };
            let Some(first) = nodes.first().and_then(|n| get_source_file_of_node(*n)) else {
                self.gap(
                    "export_without_declaration",
                    format!("{name} has no declaration"),
                    at_file(),
                );
                continue;
            };
            if !in_project(first.file_name()) {
                continue;
            }
            let site = if alias {
                exported.declarations().first().copied()
            } else {
                None
            };
            if first != self.source && site.is_none() {
                if !starred {
                    starred = true;
                    self.gap(
                        "export_star_not_read",
                        format!("names re-exported through export * are not published at {file}"),
                        at_file(),
                    );
                }
                continue;
            }
            self.publish_exports(name, symbol, site, alias)?;
        }
        Ok(())
    }

    fn publish_exports(
        &mut self,
        name: &str,
        symbol: P<Symbol>,
        site: Option<P<Node>>,
        alias: bool,
    ) -> Result<()> {
        let nodes = symbol.declarations();
        let overloads = nodes
            .iter()
            .any(|n| n.kind() == Kind::FunctionDeclaration && n.body().is_none());
        let alias_site = site.map(|node| self.citation(node)).transpose()?;
        let mut carried = 0;
        for &node in nodes {
            if overloads && node.kind() == Kind::FunctionDeclaration && node.body().is_some() {
                continue;
            }
            let (node, kind) = match node.kind() {
                Kind::VariableDeclaration => match inline_function(node.initializer()) {
                    Some(fn_node) => (fn_node, Kind::FunctionDeclaration),
                    None => (node, node.kind()),
                },
                kind => (node, kind),
            };
            let Some(record) = self.record(node, kind, name)? else {
                continue;
            };
            carried += 1;
            if alias && carried > 1 {
                continue;
            }
            self.output.symbols.push(Declaration {
                module: relative(self.source.file_name()).to_owned(),
                name: name.to_owned(),
                declared_name: symbol.name().to_owned(),
                declaration: self.citation(node)?,
                exported: true,
                alias,
                alias_site: alias_site.clone(),
                parent: None,
                visibility: None,
                is_test: None,
                is_static: None,
                record,
            });
        }
        if alias && carried > 1 {
            self.gap(
                "alias_overloads_not_carried",
                format!(
                    "{name} re-exports {carried} declarations of {}; the alias names the first",
                    symbol.name()
                ),
                alias_site,
            );
        }
        Ok(())
    }
}
