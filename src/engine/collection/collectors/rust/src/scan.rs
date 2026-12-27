// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one Rust file: each path that starts at a crate name, each `mod` declaration, and
//! each thing that the scan cannot read (a concern, which becomes UNKNOWN).
//!
//! The scan does not know which names are crates. It records the first segment of each qualified
//! path, and `resolve.rs` decides which of them name a crate.

use std::collections::BTreeSet;

use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Attribute, Expr, ExprLit, Item, ItemExternCrate, ItemMacro, ItemMod, ItemUse, Lit, Macro, Meta,
};

use crate::attrs::model::KNOWN;
use crate::attrs::{
    impl_item_attributes, item_attributes, path_literal, scoped_nodes, statement_attributes,
    trait_item_attributes, Scope,
};
use crate::definitions::Holder;
use crate::net;
pub(crate) use crate::site::Site;
use crate::tokens::{attribute_chains, plain, read_value, LINTS, MESSAGE_KEYS};
use attributes::{attribute_strings, concern, expansion, helper_strings};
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
    features: &BTreeSet<String>,
    exclude_tests: bool,
) -> Result<Scan, String> {
    scan_sources(text, features, Scope::new(exclude_tests, false, None))
}

pub(crate) fn scan_sources(
    text: &str,
    features: &BTreeSet<String>,
    scope: Scope<'_>,
) -> Result<Scan, String> {
    let file = parse(text)?;
    let mut visitor = Visitor {
        types: Default::default(),
        variants: Default::default(),
        walker: Walker {
            lines: text.split('\n').collect(),
            features,
            scope,
            inline: Vec::new(),
            inline_starts: Vec::new(),
            absolute_use: false,
            public_use: false,
            in_macro: None,
            block_ends: Vec::new(),
            holder: Holder::default(),
            gates: Gates::default(),
            helpers: crate::attrs::model::Context::default(),
            tools: !crate::attrs::kinds::no_tools(&file.attrs),
            derives: Vec::new(),
            out: Scan {
                tally: Tally::of(&file, scope),
                plain: plain_places::read(&file),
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
    visitor.walker.out.conditional_use = safety.conditional_use;
    visitor.walker.out.conditional_bindings = safety.conditional_bindings;
    visitor.walker.out.conditional_globs = safety.conditional_globs;
    visitor.walker.out.restricted_bindings = safety.restricted_bindings;
    visitor.walker.out.body_macros = safety.body_macros;
    visitor.walker.out.module_macros = safety.module_macros;
    visitor.walker.out.placed_macros = safety.placed_macros;
    visitor.visit_file(&file);
    attributes::finish(&mut visitor.walker);
    signature::finish(
        &mut visitor.walker.out,
        &safety.generics,
        &visitor.types,
        &visitor.variants,
    );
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
#[path = "scan_plain.rs"]
mod plain_places;

/// The walk of a file: the state that the files below fill, and the visit of the syntax tree.
struct Visitor<'a, 'ast> {
    walker: Walker<'a>,
    types: std::collections::BTreeMap<(i64, i64), &'ast syn::Type>,
    variants: std::collections::BTreeMap<(i64, i64), &'ast syn::Fields>,
}

impl<'ast> Visitor<'_, 'ast> {
    fn excludes(&self, attributes: &[Attribute]) -> bool {
        self.walker.scope.excludes(attributes)
    }

    /// An attribute holds paths in its name, its tokens and its strings.
    pub(super) fn attribute(&mut self, attr: &'ast Attribute) {
        expansion(&mut self.walker, &attr.meta, 0);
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
        if let Meta::List(list) = &attr.meta {
            net::walk(list.tokens.clone(), &mut self.walker.out.mentioned);
        }
        if let (Meta::List(list), false) = (&attr.meta, lint) {
            match attribute_chains(list.tokens.clone()) {
                Some(found) => self.walker.refer_chains(found, &Via::Path),
                None => concern(
                    &mut self.walker,
                    "An attribute is nested too deep".to_owned(),
                    list.delimiter.span().join(),
                ),
            }
            let helper = !self.walker.helpers.candidates.is_empty()
                && KNOWN
                    .iter()
                    .any(|k| k.helpers.iter().any(|name| path.is_ident(name)));
            if helper {
                helper_strings(&mut self.walker, attr, list);
            } else {
                attribute_strings(&mut self.walker, list, &Via::Path);
            }
        }
        if let (Meta::NameValue(pair), false) = (&attr.meta, lint) {
            self.name_value(&names, &pair.value);
        }
    }

    /// The value of `key = value`. A string is read as under any key of a list; another
    /// expression (`doc = crate_a::readme!()`) is walked like code.
    fn name_value(&mut self, key: &[String], value: &'ast Expr) {
        let Expr::Lit(ExprLit { lit, .. }) = value else {
            self.visit_expr(value);
            return;
        };
        let (Lit::Str(text), Some(name)) = (lit, key.last()) else {
            return;
        };
        if MESSAGE_KEYS.contains(&name.as_str()) {
            return;
        }
        net::note_string(&text.value(), &mut self.walker.out.mentioned);
        let mut found = Vec::new();
        if read_value(&text.value(), text.span(), &mut found).is_none() {
            let reason = "A string in an attribute holds a path that the scan cannot read";
            concern(&mut self.walker, reason.to_owned(), text.span());
        }
        self.walker.refer_chains(found, &Via::Path);
    }
}

impl<'ast> Visit<'ast> for Visitor<'_, 'ast> {
    scoped_nodes!(excludes);

    fn visit_type(&mut self, ty: &'ast syn::Type) {
        if self.walker.blocks() == 0 {
            if let Some(at) = crate::site::coordinates(ty.span().start()) {
                self.types.entry(at).or_insert(ty);
            }
        }
        visit::visit_type(self, ty);
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        for variant in &item.variants {
            if let Some(at) = crate::site::coordinates(variant.ident.span().start()) {
                self.variants.insert(at, &variant.fields);
            }
        }
        visit::visit_item_enum(self, item);
    }

    fn visit_item(&mut self, item: &'ast Item) {
        if self.excludes(item_attributes(item)) {
            // Keep only the files of `mod x;` below: the tree must claim them as test scope.
            let kept = std::mem::take(&mut self.walker.out);
            let derives = self.walker.derives.len();
            visit::visit_item(self, item);
            self.walker.derives.truncate(derives);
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
        let tools = self.walker.tools;
        self.walker.tools &= !crate::attrs::kinds::no_tools(item_attributes(item));
        let context =
            crate::attrs::model::Context::of(item, self.walker.blocks() > 0, self.walker.tools);
        let helpers = std::mem::replace(&mut self.walker.helpers, context);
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
        self.walker.helpers = helpers;
        self.walker.tools = tools;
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

    // AD-614: a string of code is a value. Only a path-shaped one (`name::rest`) stays in the net;
    // a bare word (`"core"`) names no crate.
    fn visit_lit_str(&mut self, text: &'ast syn::LitStr) {
        net::note_path_string(&text.value(), &mut self.walker.out.mentioned);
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
        let span = node.use_token.span;
        attributes::gate(&mut self.walker, &node.attrs, "use", span);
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
        if self.walker.gates.gated() {
            let inline = self.walker.inline.clone();
            self.walker.out.conditional_inlines.insert(inline);
        }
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
pub(crate) use state::{Child, Concern, MacroCall, MacroDef, Reference, Scan, Via};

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
pub(crate) mod signature;

/// Which attributes keep an item as written, and which inline modules a `cfg` may remove.
#[path = "scan_gates.rs"]
mod gates;

/// The read of a `use` item: its leaves, the names that they bind and the globs.
#[path = "scan_use.rs"]
mod use_items;

#[cfg(test)]
#[path = "../tests/unit/scan_tests.rs"]
mod tests;
