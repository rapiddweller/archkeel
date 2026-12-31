// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The generic parameters of a file, and the names of its imports that are not public.

use std::collections::BTreeSet;

use syn::visit::{self, Visit};
use syn::GenericParam;

use crate::attrs::scoped_nodes;
use crate::tokens::plain;

pub(super) struct Safety {
    pub generics: BTreeSet<String>,
    pub restricted_bindings: BTreeSet<String>,
}

pub(super) fn read(file: &syn::File, scope: crate::attrs::Scope<'_>) -> Safety {
    let mut found = Names {
        scope,
        ..Names::default()
    };
    found.visit_file(file);
    Safety {
        generics: found.generics,
        restricted_bindings: found.restricted_bindings,
    }
}

#[derive(Default)]
struct Names<'a> {
    generics: BTreeSet<String>,
    restricted_bindings: BTreeSet<String>,
    scope: crate::attrs::Scope<'a>,
}

impl Names<'_> {
    fn use_tree(&mut self, tree: &syn::UseTree, parent: Option<&syn::Ident>) {
        match tree {
            syn::UseTree::Path(path) => self.use_tree(&path.tree, Some(&path.ident)),
            syn::UseTree::Name(name) => {
                let ident = if name.ident == "self" {
                    parent
                } else {
                    Some(&name.ident)
                };
                if let Some(ident) = ident {
                    self.restricted_bindings.insert(plain(ident));
                }
            }
            syn::UseTree::Rename(rename) => {
                self.restricted_bindings.insert(plain(&rename.rename));
            }
            syn::UseTree::Glob(_) => {}
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.use_tree(item, parent);
                }
            }
        }
    }
}

impl<'ast> Visit<'ast> for Names<'_> {
    scoped_nodes!(scope.excludes);

    fn visit_foreign_item(&mut self, item: &'ast syn::ForeignItem) {
        if !self.scope.excludes(crate::attrs::foreign_attributes(item)) {
            visit::visit_foreign_item(self, item);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if !self
            .scope
            .excludes(crate::attrs::impl_item_attributes(item))
        {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast syn::TraitItem) {
        if !self
            .scope
            .excludes(crate::attrs::trait_item_attributes(item))
        {
            visit::visit_trait_item(self, item);
        }
    }

    fn visit_item(&mut self, node: &'ast syn::Item) {
        if self.scope.excludes(crate::attrs::item_attributes(node)) {
            return;
        }
        visit::visit_item(self, node);
    }

    fn visit_stmt(&mut self, node: &'ast syn::Stmt) {
        if self
            .scope
            .excludes(crate::attrs::statement_attributes(node))
        {
            return;
        }
        visit::visit_stmt(self, node);
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if !matches!(node.vis, syn::Visibility::Public(_)) {
            self.use_tree(&node.tree, None);
        }
        visit::visit_item_use(self, node);
    }

    fn visit_generic_param(&mut self, node: &'ast GenericParam) {
        let name = match node {
            GenericParam::Type(value) => Some(&value.ident),
            GenericParam::Const(value) => Some(&value.ident),
            GenericParam::Lifetime(_) => None,
        };
        if let Some(name) = name {
            self.generics.insert(plain(name));
        }
        visit::visit_generic_param(self, node);
    }
}

#[cfg(test)]
#[path = "../tests/unit/scan_path_safety_tests.rs"]
mod tests;
