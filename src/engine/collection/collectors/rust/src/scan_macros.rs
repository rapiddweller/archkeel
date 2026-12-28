// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the paths that macro calls and `macro_rules!` bodies write. No macro is expanded.

use std::collections::BTreeSet;

use proc_macro2::{Group, Span, TokenStream, TokenTree};
use syn::{parse::Parser, Block, ItemMacro, Macro};

use super::attributes::{concern, token_attributes};
use super::state::{MacroCall, MacroDef, Walker};
use crate::definitions::Holder;
use crate::plant;
use crate::tokens::{chains, is_punct, plain, words, Chain};

const ITEMS: [&str; 8] = [
    "const", "enum", "fn", "mod", "static", "struct", "trait", "type",
];

pub(crate) const UNREAD_INCLUDE: &str = "The macro include! adds code that the scan does not read";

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
    // An opaque transcriber is not proof of absence. Never interpret substitutions.
    let mut opaque = false;
    let body: TokenStream = bodies(&tokens)
        .map(|group| {
            opaque |= Block::parse_within.parse2(group.stream()).is_err();
            TokenTree::Group(group.clone())
        })
        .collect();
    let mut names = BTreeSet::new();
    words(body.clone(), 0, &mut names);
    token_attributes(walker, body.clone(), 0, ident.span());
    let unread = written_paths(walker, body, ident.span());
    walker.out.macro_defs.push(MacroDef {
        name: plain(ident),
        site: walker.site(ident.span()),
        unread_path: opaque || !unread.is_empty(),
        unread_group: unread.iter().any(|path| !path.metavariable),
        words: names,
    });
}

/// The paths as written in macro tokens. A path that a metavariable starts has no written start;
/// `$crate` names the crate of the definition. The answer: the paths that the tokens do not give.
fn written_paths(walker: &mut Walker<'_>, tokens: TokenStream, span: Span) -> Vec<Chain> {
    let found = chains(tokens, false).unwrap_or_else(|| {
        let reason = "A macro has tokens nested too deep to read".to_owned();
        concern(walker, reason, span);
        vec![Chain {
            names: Vec::new(),
            span,
            absolute: false,
            metavariable: true,
        }]
    });
    let (unread, written) = found.into_iter().partition(Chain::unread);
    walker.refer_written(written);
    unread
}

pub(super) fn macro_call(walker: &mut Walker<'_>, node: &Macro) {
    let Some(first) = node.path.segments.first() else {
        return;
    };
    let span = first.ident.span();
    let site = walker.site(span);
    let place = (site.line, site.column);
    if node.path.is_ident("include") {
        let path = node.parse_body::<syn::LitStr>().ok();
        let file = (path.map(|path| path.value()), site.clone());
        walker.out.includes.push(file);
        concern(walker, UNREAD_INCLUDE.to_owned(), span);
    }
    let mut names = BTreeSet::new();
    words(node.tokens.clone(), 0, &mut names);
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
            writes_pub: names.contains("pub"),
        });
    }
    if !plant::lose("call") {
        walker.out.macro_calls += 1;
    }
    token_attributes(walker, node.tokens.clone(), 0, span);
    if !written_paths(walker, node.tokens.clone(), span).is_empty() {
        walker.out.unread_calls.insert(place);
    }
}
