// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one Rust file: each path that starts at a crate name, each `mod` declaration, and
//! each thing that the scan cannot read (a concern, which becomes UNKNOWN).
//!
//! The scan does not know which names are crates. It records the first segment of each qualified
//! path, and `resolve.rs` decides which of them name a crate.

#[cfg(test)]
use std::collections::BTreeSet;

use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Item, ItemExternCrate, ItemMacro, ItemMod, ItemUse, Macro, Meta};

use crate::attrs::{
    impl_item_attributes, item_attributes, path_literal, scoped_nodes, statement_attributes,
    trait_item_attributes, Scope,
};
use crate::definitions::Holder;
pub(crate) use crate::site::Site;
use crate::tokens::{attribute_chains, plain, LINTS};
use attributes::concern;
use define::{
    define_impl_item, define_item, define_trait_item, enter_impl, enter_trait, foreign_name,
};
use gates::{item_name, Gates};
use macros::{macro_call, macro_rules};
use use_items::{bind, extern_crate, use_item};

/// Scan one file. The tree claims files under test-only cfg so they are not reported as orphans.
#[cfg(test)]
pub(crate) fn scan(
    text: &str,
    _features: &BTreeSet<String>,
    exclude_tests: bool,
) -> Result<Scan, String> {
    scan_sources(text, Scope::new(exclude_tests, false, None))
}

pub(crate) fn scan_sources(text: &str, scope: Scope<'_>) -> Result<Scan, String> {
    let file = parse(text)?;
    let mut visitor = Visitor {
        walker: Walker {
            lines: text.split('\n').collect(),
            scope,
            inline: Vec::new(),
            inline_starts: Vec::new(),
            absolute_use: false,
            public_use: false,
            block_ends: Vec::new(),
            holder: Holder::default(),
            gates: Gates::default(),
            out: Scan {
                tally: Tally::of(&file, scope),
                ..Scan::default()
            },
        },
    };
    visitor.walker.out.test_only = scope.excludes_file(&file.attrs);
    visitor.walker.out.test_build = crate::attrs::test_build_only(&file.attrs);
    visitor.walker.out.gated_file = !gates::module_inert(&file.attrs, scope.code_index);
    visitor.walker.out.calls = calls::read(&visitor.walker.lines, scope, &file);
    let safety = path_safety::read(&file, scope);
    visitor.walker.out.generic_paths = safety.generic_paths;
    visitor.walker.out.restricted_bindings = safety.restricted_bindings;
    visitor.visit_file(&file);
    Ok(visitor.walker.out)
}

fn parse(text: &str) -> Result<syn::File, String> {
    syn::parse_file(text).map_err(|error| {
        format!(
            "unparseable construct at line {}",
            error.span().start().line
        )
    })
}

/// Read call sites with the same syntax walk used during collection.
pub(crate) fn written_calls(
    text: &str,
    lines: &[&str],
    exclude_tests: bool,
    code_index: bool,
) -> Result<Vec<crate::definitions::Call>, String> {
    if crate::nesting::too_deep(text) {
        return Err("Rust call source exceeds the syntax nesting limit".to_owned());
    }
    Ok(calls::read(
        lines,
        Scope::new(exclude_tests, code_index, None),
        &parse(text)?,
    )
    .sites)
}

#[path = "scan_path_safety.rs"]
mod path_safety;

/// The walk of a file: the state that the files below fill, and the visit of the syntax tree.
struct Visitor<'a> {
    walker: Walker<'a>,
}

impl Visitor<'_> {
    fn excludes(&self, attributes: &[Attribute]) -> bool {
        self.walker.scope.excludes(attributes)
    }

    /// An attribute holds paths in its name, its tokens and its strings.
    pub(super) fn attribute(&mut self, attr: &Attribute) {
        let path = attr.path();
        // The text of a doc comment is no code. A `doc` with an expression is read below.
        let text =
            matches!(&attr.meta, Meta::NameValue(pair) if matches!(pair.value, Expr::Lit(_)));
        // A cfg predicate names configuration values, never Rust paths.
        if (path.is_ident("cfg") && matches!(attr.meta, Meta::List(_)))
            || (path.is_ident("doc") && text)
        {
            return;
        }
        let names: Vec<String> = path.segments.iter().map(|s| plain(&s.ident)).collect();
        if names.len() > 1 {
            self.walker.out.tally.unseen += 1;
            self.walker.refer(
                &names,
                path.segments
                    .first()
                    .map_or(Span::call_site(), |s| s.ident.span()),
            );
        }
        // A lint attribute holds lint names and a `reason` text, not paths of the file.
        let lint = LINTS.iter().any(|lint| path.is_ident(lint));
        if let (Meta::List(list), false) = (&attr.meta, lint) {
            match attribute_chains(list.tokens.clone()) {
                Some(found) => self.walker.refer_written(found),
                None => concern(
                    &mut self.walker,
                    "An attribute is nested too deep".to_owned(),
                    list.delimiter.span().join(),
                ),
            }
            let span = list.delimiter.span().join();
            attributes::attribute_strings(&mut self.walker, list.tokens.clone(), span);
        }
        if let (Meta::NameValue(pair), false) = (&attr.meta, lint) {
            if let Expr::Lit(value) = &pair.value {
                if let (syn::Lit::Str(text), Some(key)) = (&value.lit, names.last()) {
                    attributes::attribute_value(&mut self.walker, key, text);
                }
            } else {
                self.visit_expr(&pair.value);
            }
        }
    }
}

impl<'ast> Visit<'ast> for Visitor<'_> {
    scoped_nodes!(excludes);

    fn visit_item(&mut self, item: &'ast Item) {
        if self.excludes(item_attributes(item)) {
            // Keep only the files of `mod x;` below: the tree must claim them as test scope.
            let kept = std::mem::take(&mut self.walker.out);
            visit::visit_item(self, item);
            let found = std::mem::replace(&mut self.walker.out, kept).children;
            let tests = found.into_iter().map(|child| Child {
                test: true,
                ..child
            });
            self.walker.out.children.extend(tests);
            return;
        }
        if let Some(name) = item_name(item) {
            bind(&mut self.walker, name);
        }
        define_item(&mut self.walker, item);
        let outer = match item {
            Item::Impl(item) if self.walker.blocks() == 0 => {
                Some(enter_impl(&mut self.walker, item))
            }
            Item::Trait(item) if self.walker.blocks() == 0 => {
                Some(enter_trait(&mut self.walker, item))
            }
            _ => None,
        };
        if outer.is_some() {
            self.walker.gates.enter_item(item_attributes(item));
        }
        visit::visit_item(self, item);
        if let Some(holder) = outer {
            self.walker.gates.leave();
            self.walker.holder = holder;
        }
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if !(self.excludes(impl_item_attributes(item))) {
            define_impl_item(&mut self.walker, item);
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast syn::TraitItem) {
        if !(self.excludes(trait_item_attributes(item))) {
            define_trait_item(&mut self.walker, item);
            visit::visit_trait_item(self, item);
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        if !(self.excludes(statement_attributes(stmt))) {
            visit::visit_stmt(self, stmt);
        }
    }

    fn visit_foreign_item(&mut self, item: &'ast syn::ForeignItem) {
        if self.excludes(crate::attrs::foreign_attributes(item)) {
            return;
        }
        if let Some(name) = foreign_name(item) {
            bind(&mut self.walker, name);
        }
        visit::visit_foreign_item(self, item);
    }

    fn visit_attribute(&mut self, attr: &'ast Attribute) {
        self.attribute(attr);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if path.segments.len() > 1 {
            let names: Vec<String> = path.segments.iter().map(|s| plain(&s.ident)).collect();
            if let Some(first) = path.segments.first() {
                self.walker.refer_as(
                    &names,
                    first.ident.span(),
                    (path.leading_colon.is_some(), &Via::Path),
                );
            }
        }
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, node: &'ast Macro) {
        macro_call(&mut self.walker, node);
        visit::visit_macro(self, node);
    }

    fn visit_item_macro(&mut self, node: &'ast ItemMacro) {
        if node.mac.path.is_ident("macro_rules") {
            macro_rules(&mut self.walker, node);
            for attr in &node.attrs {
                self.attribute(attr);
            }
            return;
        }
        visit::visit_item_macro(self, node);
    }

    fn visit_item_extern_crate(&mut self, node: &'ast ItemExternCrate) {
        extern_crate(&mut self.walker, node);
    }

    fn visit_block(&mut self, node: &'ast syn::Block) {
        let end = node.brace_token.span.close().end();
        self.walker
            .block_ends
            .push((to_i64(end.line), to_i64(end.column)));
        visit::visit_block(self, node);
        self.walker.block_ends.pop();
    }

    /// `pub(in crate::a)` restricts visibility: it is no use of the module `a`.
    fn visit_visibility(&mut self, _: &'ast syn::Visibility) {}

    fn visit_item_use(&mut self, node: &'ast ItemUse) {
        for attr in &node.attrs {
            self.attribute(attr);
        }
        use_item(&mut self.walker, node);
    }

    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        let span = node.mod_token.span;
        attributes::gate(&mut self.walker, &node.attrs, "module", span);
        let name = plain(&node.ident);
        let start = match &node.vis {
            syn::Visibility::Inherited => span,
            visible => visible.span(),
        }
        .start();
        self.walker
            .inline_starts
            .push((to_i64(start.line), to_i64(start.column)));
        if node.content.is_none() {
            match path_literal(&node.attrs) {
                Ok(path) => {
                    let site = self.walker.site(node.ident.span());
                    let inline = self.walker.inline.clone();
                    self.walker.out.children.push(Child {
                        name,
                        path,
                        inline,
                        test: self.excludes(&node.attrs),
                        gated: !gates::module_inert(&node.attrs, self.walker.scope.code_index)
                            || self.walker.gates.gated(),
                        gates: (!self.walker.gates.gated())
                            .then(|| gates::module_cfg(&node.attrs))
                            .flatten(),
                        test_build: crate::attrs::test_build_only(&node.attrs)
                            || self.walker.gates.test_build(),
                        gate_site: self.walker.site(span),
                        starts: self.walker.inline_starts.clone(),
                        site,
                    });
                }
                Err(reason) => concern(&mut self.walker, reason, span),
            }
            for attr in &node.attrs {
                self.attribute(attr);
            }
            self.walker.inline_starts.pop();
            return;
        }
        for attr in &node.attrs {
            self.attribute(attr);
        }
        self.walker.inline.push(name);
        self.walker.out.inlines.push(self.walker.inline.clone());
        self.walker
            .gates
            .enter_module(&node.attrs, self.walker.scope.code_index);
        if let Some((_, items)) = &node.content {
            for item in items {
                self.visit_item(item);
            }
        }
        self.walker.gates.leave();
        self.walker.inline.pop();
        self.walker.inline_starts.pop();
    }
}

/// The state of the scan: the facts and the walker that holds them.
#[path = "scan_calls.rs"]
mod calls;

#[path = "scan_state.rs"]
mod state;
use state::{to_i64, Walker};
pub(crate) use state::{Child, MacroCall, Reference, Scan, Via};

/// The read of an attribute: its path, its tokens, its strings and the value of `key = value`.
#[path = "scan_attributes.rs"]
mod attributes;

/// The read of `macro_rules!` definitions and macro calls: what their bodies hold.
#[path = "scan_macros.rs"]
mod macros;

/// The second count of the nodes that must end as an outcome (`edges_extracted.rs`).
#[path = "scan_extracted.rs"]
mod extracted;
pub(crate) use extracted::Tally;

/// The read of the items that a file defines: names, forms and visibility.
#[path = "scan_definitions.rs"]
mod define;

#[path = "scan_signature.rs"]
mod signature;

/// Which attributes keep an item as written, and which inline modules a `cfg` may remove.
#[path = "scan_gates.rs"]
mod gates;

/// The read of a `use` item: its leaves, the names that they bind and the globs.
#[path = "scan_use.rs"]
mod use_items;

#[cfg(test)]
#[path = "../tests/unit/scan_tests.rs"]
mod tests;
