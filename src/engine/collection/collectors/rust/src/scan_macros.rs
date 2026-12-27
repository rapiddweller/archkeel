// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the paths that macro calls and `macro_rules!` bodies write. No macro is expanded.

use std::collections::BTreeSet;

use proc_macro2::{Group, Span, TokenStream, TokenTree};
use syn::{ItemMacro, Macro};

use super::attributes::{attribute_strings, concern};
use super::state::{MacroCall, MacroDef, Walker};
use crate::definitions::Holder;
use crate::plant;
use crate::tokens::{chains, is_punct, plain, unfinished_path, words, Chain};

const ITEMS: [&str; 8] = [
    "const", "enum", "fn", "mod", "static", "struct", "trait", "type",
];

const UNREAD_INCLUDE: &str = "The macro include! adds code that the scan does not read";

/// The transcriber of each arm: the group after `=>`.
fn bodies(tokens: &[TokenTree]) -> impl Iterator<Item = &Group> {
    tokens.windows(3).filter_map(|window| match window {
        [eq, gt, TokenTree::Group(body)] if is_punct(eq, '=') && is_punct(gt, '>') => Some(body),
        _ => None,
    })
}

pub(super) fn macro_rules(walker: &mut Walker<'_>, node: &ItemMacro) {
    let Some(ident) = &node.ident else { return };
    let tokens: Vec<_> = node.mac.tokens.clone().into_iter().collect();
    // The body is code of this file: each path that it writes is a use by this module.
    let body: TokenStream = bodies(&tokens).cloned().map(TokenTree::Group).collect();
    let mut names = BTreeSet::new();
    words(body.clone(), 0, &mut names);
    written_include(walker, &names, ident.span());
    walker.out.macro_defs.push(MacroDef {
        name: plain(ident),
        opens_path: chains(body.clone()).is_some_and(|found| found.iter().any(starts_open)),
        words: names,
    });
    if unfinished_path(body.clone(), 0) {
        let site = walker.site(ident.span());
        walker.out.unfinished_paths.push((plain(ident), site));
    }
    attribute_strings(walker, body.clone(), ident.span());
    written_paths(walker, body, ident.span());
}

/// `include!` in macro tokens opens a file that the scan does not read.
fn written_include(walker: &mut Walker<'_>, names: &BTreeSet<String>, span: Span) {
    if names.contains("include") {
        concern(walker, UNREAD_INCLUDE.to_owned(), span);
    }
}

/// A parameter of the macro starts the path. `$crate` is no parameter.
fn starts_open(chain: &Chain) -> bool {
    chain.metavariable && chain.names.first().is_some_and(|name| name != "crate")
}

/// The paths as written in macro tokens. A path that a metavariable starts has no written start;
/// `$crate` names the crate of the definition.
fn written_paths(walker: &mut Walker<'_>, tokens: TokenStream, span: Span) {
    let Some(mut found) = chains(tokens) else {
        let reason = "A macro has tokens nested too deep to read".to_owned();
        return concern(walker, reason, span);
    };
    found.retain(|chain| !starts_open(chain));
    walker.refer_written(found);
}

pub(super) fn macro_call(walker: &mut Walker<'_>, node: &Macro) {
    let Some(first) = node.path.segments.first() else {
        return;
    };
    let span = first.ident.span();
    let site = walker.site(span);
    if node.path.is_ident("include") {
        let path = node.parse_body::<syn::LitStr>().ok();
        let file = (path.map(|path| path.value()), site.clone());
        walker.out.includes.push(file);
        concern(walker, UNREAD_INCLUDE.to_owned(), span);
    }
    let mut names = BTreeSet::new();
    words(node.tokens.clone(), 0, &mut names);
    written_include(walker, &names, span);
    // The name search of the code index shows where an item that it does not list is written.
    if walker.scope.code_index && ITEMS.iter().any(|word| names.contains(*word)) {
        let reason = "A macro call writes an item that the scan does not list".to_owned();
        concern(walker, reason, span);
    }
    let module_level = walker.blocks() == 0 && matches!(walker.holder, Holder::Module);
    if let (true, Some(last)) = (module_level, node.path.segments.last()) {
        walker.out.module_calls.push(MacroCall {
            name: plain(&last.ident),
            site,
            scope: walker.inline.clone(),
            words: names,
        });
    }
    if !plant::lose("call") {
        walker.out.macro_calls += 1;
    }
    written_paths(walker, node.tokens.clone(), span);
}
