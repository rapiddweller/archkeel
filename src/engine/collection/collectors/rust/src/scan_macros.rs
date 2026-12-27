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
use crate::resolve::SYSROOT;
use crate::tokens::{chains, is_punct, plain, rooted, words};
use crate::tree::Module;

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
    let before = walker.out.references.len();
    attribute_strings(walker, body.clone(), ident.span());
    let open_path = written_paths(walker, body, ident.span());
    let mut paths = walker.out.references[before..].iter();
    let writes_path = paths.any(|path| SYSROOT.split(' ').all(|name| name != path.root));
    walker.out.macro_defs.push(MacroDef {
        name: plain(ident),
        words: names,
        writes_path,
        open_path,
    });
}

/// The macros whose body `holds` something, also through a macro that the body names.
pub(crate) fn macros_that<'a>(
    modules: &'a [Module],
    holds: impl Fn(&MacroDef) -> bool,
) -> BTreeSet<&'a str> {
    let defs = || modules.iter().flat_map(|module| &module.scan.macro_defs);
    let mut found: BTreeSet<_> = (defs().filter(|def| holds(def)))
        .map(|def| def.name.as_str())
        .collect();
    loop {
        let before = found.len();
        let more = defs().filter(|def| def.words.iter().any(|w| found.contains(w.as_str())));
        found.extend(more.map(|def| def.name.as_str()).collect::<Vec<_>>());
        if found.len() == before {
            return found;
        }
    }
}

/// The paths as written in macro tokens. A path that a metavariable starts has no written start;
/// `$crate` names the crate of the definition. The result is true when a call gives the rest of a path.
fn written_paths(walker: &mut Walker<'_>, tokens: TokenStream, span: Span) -> bool {
    let Some(mut found) = chains(tokens) else {
        let reason = "A macro has tokens nested too deep to read".to_owned();
        concern(walker, reason, span);
        return true;
    };
    found.retain(|chain| !chain.metavariable || chain.names.first().is_some_and(|n| n == "crate"));
    let open = (found.iter()).any(|chain| chain.open && rooted(&chain.names));
    found.retain(|chain| chain.names.len() > 1);
    walker.refer_written(found);
    open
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
        let reason = "The macro include! adds code that the scan does not read".to_owned();
        concern(walker, reason, span);
    }
    let module_level = walker.blocks() == 0 && matches!(walker.holder, Holder::Module);
    if let (true, Some(last)) = (module_level, node.path.segments.last()) {
        let mut names = BTreeSet::new();
        words(node.tokens.clone(), 0, &mut names);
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
