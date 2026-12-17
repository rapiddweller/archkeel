// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The second count of the extraction invariant (`edges_extracted.rs`). A visitor apart from the
//! walker of `scan.rs` counts the `use` leaves, the `extern crate` items, the qualified paths and
//! the macro calls of the tree. Each of them must end as a record, a gap, or a local path that
//! gives no edge. The count shares no code with the walker except the rule of which items the
//! scan leaves out.

use syn::visit::{self, Visit};
use syn::{ImplItem, Item, ItemExternCrate, ItemMacro, ItemUse, Macro, TraitItem, UseTree};

use crate::attrs::{
    impl_item_attributes, item_attributes, scoped_nodes, statement_attributes,
    trait_item_attributes, Scope,
};
use crate::tokens::LINTS;

/// What the count of a file needs, besides the references and macro calls that the scan holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Tally {
    /// Use leaves, `extern crate` items, qualified paths and macro calls of the tree.
    pub expected: usize,
    /// References that the tree does not show as nodes: paths of attributes and paths that the
    /// scan reads in the tokens of a macro or an attribute.
    pub unseen: usize,
    /// Calls that the scan reads in the tokens of a macro call: they are no node of the tree.
    pub hidden: usize,
}

impl Tally {
    /// The count of the nodes of the tree that must end as an outcome.
    pub(crate) fn of(file: &syn::File, scope: Scope<'_>) -> Self {
        let mut nodes = Nodes { scope, found: 0 };
        nodes.visit_file(file);
        Self {
            expected: nodes.found,
            ..Self::default()
        }
    }
}

struct Nodes<'a> {
    scope: Scope<'a>,
    found: usize,
}

/// The leaves of a `use` tree: a name, a rename or a glob. A leaf with no segment at all
/// (`use ::*;`, `use self as x;`) names no path, so the scan reads none.
fn leaves(tree: &UseTree, prefixed: bool) -> usize {
    match tree {
        UseTree::Path(path) => leaves(&path.tree, true),
        UseTree::Group(group) => group.items.iter().map(|item| leaves(item, prefixed)).sum(),
        UseTree::Glob(_) => usize::from(prefixed),
        UseTree::Name(syn::UseName { ident }) | UseTree::Rename(syn::UseRename { ident, .. }) => {
            usize::from(prefixed || ident != "self")
        }
    }
}

impl<'ast> Visit<'ast> for Nodes<'_> {
    scoped_nodes!(scope.excludes);

    fn visit_foreign_item(&mut self, item: &'ast syn::ForeignItem) {
        if !self.scope.excludes(crate::attrs::foreign_attributes(item)) {
            visit::visit_foreign_item(self, item);
        }
    }

    fn visit_item(&mut self, item: &'ast Item) {
        if !self.scope.excludes(item_attributes(item)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        if !self.scope.excludes(impl_item_attributes(item)) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        if !self.scope.excludes(trait_item_attributes(item)) {
            visit::visit_trait_item(self, item);
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        if !self.scope.excludes(statement_attributes(stmt)) {
            visit::visit_stmt(self, stmt);
        }
    }

    /// The path of an attribute and the tokens of a list are read as `unseen`. The value of
    /// `key = value` is code when it is no literal (`doc = include_str!("x")`): its macro calls
    /// and paths are nodes. A lint attribute is not read.
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        if let syn::Meta::NameValue(pair) = &attr.meta {
            let lint = LINTS.iter().any(|lint| pair.path.is_ident(lint));
            if !lint && !matches!(pair.value, syn::Expr::Lit(_)) {
                self.visit_expr(&pair.value);
            }
        }
    }

    fn visit_visibility(&mut self, _: &'ast syn::Visibility) {}

    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.found += usize::from(path.segments.len() > 1);
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, node: &'ast Macro) {
        self.found += 1;
        visit::visit_macro(self, node);
    }

    /// A `macro_rules!` body is read as tokens: the scan counts what it finds there as `unseen`.
    fn visit_item_macro(&mut self, node: &'ast ItemMacro) {
        if node.mac.path.is_ident("macro_rules") {
            for attr in &node.attrs {
                self.visit_attribute(attr);
            }
        } else {
            visit::visit_item_macro(self, node);
        }
    }

    fn visit_item_use(&mut self, node: &'ast ItemUse) {
        self.found += leaves(&node.tree, false);
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
    }

    /// `extern crate self as name;` names the crate and then the root of this crate.
    fn visit_item_extern_crate(&mut self, node: &'ast ItemExternCrate) {
        let own = node.ident == "self" && node.rename.is_some();
        self.found += 1 + usize::from(own);
    }
}

#[cfg(test)]
#[path = "../tests/unit/scan_extracted_tests.rs"]
mod tests;
