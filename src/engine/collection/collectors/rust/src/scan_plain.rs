// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The places of written syntax paths and imports, regardless of configuration.

use std::collections::BTreeSet;

use crate::site::coordinates;
use proc_macro2::Span;
use syn::visit::{self, Visit};
use syn::{Attribute, UseTree, Visibility};

pub(super) fn read(file: &syn::File) -> BTreeSet<(i64, i64)> {
    let mut found = Plain::default();
    found.visit_file(file);
    found.places
}

#[derive(Default)]
struct Plain {
    places: BTreeSet<(i64, i64)>,
}

impl Plain {
    fn place(&mut self, span: Span) {
        self.places.extend(coordinates(span.start()));
    }
}

impl<'ast> Visit<'ast> for Plain {
    fn visit_attribute(&mut self, _: &'ast Attribute) {}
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
