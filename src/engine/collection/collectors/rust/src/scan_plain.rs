// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The places of written uses and macro calls outside code that an attribute can remove or rewrite.

use std::collections::BTreeSet;

use proc_macro2::Span;
use syn::visit::{self, Visit};
use syn::{Attribute, Item, Macro, UseTree, Visibility};

use super::gates;
use crate::site::coordinates;

pub(super) fn read(file: &syn::File) -> BTreeSet<(i64, i64)> {
    let mut found = Plain::default();
    if gates::module_inert(&file.attrs, false) {
        found.items(&file.items);
    }
    found.places
}

#[derive(Default)]
struct Plain {
    places: BTreeSet<(i64, i64)>,
}

impl Plain {
    fn items(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Mod(node) => {
                    let content = node.content.as_ref();
                    let stays = content.filter(|_| gates::module_inert(&node.attrs, false));
                    self.items(stays.map_or(&[], |(_, items)| items));
                }
                _ if unconditional(item) => self.visit_item(item),
                _ => {}
            }
        }
    }

    fn place(&mut self, span: Span) {
        self.places.extend(coordinates(span.start()));
    }
}

/// Whether no attribute of the item, or of code inside it, can remove or rewrite code.
fn unconditional(item: &Item) -> bool {
    struct Attributes(bool);
    impl<'ast> Visit<'ast> for Attributes {
        fn visit_attribute(&mut self, node: &'ast Attribute) {
            let one = std::slice::from_ref(node);
            self.0 &= gates::type_inert(one) || gates::signature_inert(one);
        }
    }
    let mut attributes = Attributes(true);
    attributes.visit_item(item);
    attributes.0
}

impl<'ast> Visit<'ast> for Plain {
    /// The module index does not know a module in a function body.
    fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {}
    fn visit_attribute(&mut self, _: &'ast Attribute) {}
    fn visit_macro(&mut self, node: &'ast Macro) {
        if !node.path.is_ident("macro_rules") {
            if let Some(first) = node.path.segments.first() {
                self.place(first.ident.span());
            }
        }
    }
    fn visit_visibility(&mut self, _: &'ast Visibility) {}

    fn visit_path(&mut self, node: &'ast syn::Path) {
        if let Some(first) = node.segments.first() {
            self.place(first.ident.span());
        }
        visit::visit_path(self, node);
    }

    fn visit_use_tree(&mut self, node: &'ast UseTree) {
        match node {
            UseTree::Name(leaf) => self.place(leaf.ident.span()),
            UseTree::Rename(leaf) => self.place(leaf.ident.span()),
            UseTree::Glob(leaf) => self.place(leaf.star_token.spans[0]),
            UseTree::Path(_) | UseTree::Group(_) => {}
        }
        visit::visit_use_tree(self, node);
    }
}

#[cfg(test)]
#[path = "../tests/unit/scan_plain_tests.rs"]
mod tests;
