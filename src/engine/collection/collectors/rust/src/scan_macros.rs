// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written paths in calls and first-party public declarations.

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::{ItemMacro, Macro};

use super::attributes::concern;
use super::state::{Local, MacroCall, MacroDef, Via, Walker};
use crate::definitions::Holder;
use crate::macro_items::{arms, item_level};
use crate::macro_public::{head, CallTokens};
use crate::plant;
use crate::tokens::{chains, plain, MAX_DEPTH};

pub(super) fn macro_rules(walker: &mut Walker<'_>, node: &ItemMacro) {
    let Some(ident) = &node.ident else { return };
    let from = walker.site(ident.span());
    let tokens: Vec<_> = node.mac.tokens.clone().into_iter().collect();
    let exported = node
        .attrs
        .iter()
        .any(|attr| attr.path().is_ident("macro_export"));
    let local = walker
        .block_ends
        .last()
        .filter(|_| !exported)
        .map(|until| Local {
            from: (from.line, from.column),
            until: *until,
        });
    walker.out.macro_defs.push(MacroDef {
        name: plain(ident),
        local,
        item_level: item_level(&tokens),
    });
    // The body is code of this file: each path that it writes is a use by this module.
    let bodies = arms(&tokens)
        .map(|(_, body)| TokenTree::Group(body.clone()))
        .collect();
    written_paths(walker, bodies, ident.span());
}

/// The paths as written in macro tokens. A path that a metavariable starts has no written start;
/// `$crate` names the crate of the definition.
fn written_paths(walker: &mut Walker<'_>, tokens: TokenStream, span: Span) {
    let Some(mut found) = chains(tokens) else {
        let reason = "A macro has tokens nested too deep to read".to_owned();
        return concern(walker, reason, span);
    };
    found.retain(|chain| !chain.metavariable || chain.names.first().is_some_and(|n| n == "crate"));
    walker.out.plain.extend(
        found
            .iter()
            .filter_map(|chain| crate::site::coordinates(chain.span.start())),
    );
    walker.refer_chains(found, &Via::Path);
}

fn public_tokens(public: &mut CallTokens, stream: TokenStream, depth: usize) {
    if depth > MAX_DEPTH {
        public.unknown_item();
        return;
    }
    let tokens: Vec<_> = stream.into_iter().collect();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Group(group) => public_tokens(public, group.stream(), depth + 1),
            TokenTree::Ident(word) if word == "pub" => public.visibility(&tokens, at),
            _ => {}
        }
    }
}

pub(super) fn macro_call(walker: &mut Walker<'_>, node: &Macro) {
    let Some(first) = node.path.segments.first() else {
        return;
    };
    let span = first.ident.span();
    let site = walker.site(span);
    if node.path.is_ident("include") {
        let path = node.parse_body::<syn::LitStr>().ok();
        walker
            .out
            .includes
            .push((path.map(|path| path.value()), site.clone()));
        concern(
            walker,
            "The macro include! adds code that the scan does not read".to_owned(),
            span,
        );
    }
    if walker.blocks() == 0 && matches!(walker.holder, Holder::Module) {
        if let Some(name) = node.path.get_ident() {
            let mut public = CallTokens {
                head: head(node.tokens.clone()),
                ..Default::default()
            };
            public_tokens(&mut public, node.tokens.clone(), 0);
            walker.out.public_calls.push(MacroCall {
                name: plain(name),
                site,
                scope: walker.inline.clone(),
                public,
            });
        }
    }
    if !plant::lose("call") {
        walker.out.macro_calls += 1;
    }
    written_paths(walker, node.tokens.clone(), span);
}
