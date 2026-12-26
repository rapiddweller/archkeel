// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the scan reads in a `macro_rules!` definition and in a macro call. The walker of
//! `scan.rs` owns the facts; this file only fills them.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::{ItemMacro, Macro};

use super::attributes::concern;
use super::state::{Local, MacroCall, MacroDef, Via, Walker};
use crate::definitions::Holder;
use crate::macro_items::{arms, holds_impl, item_level, path_before};
use crate::net;
use crate::plant;
use crate::std_macros;
use crate::tokens::{
    called, chains, definition_names, names_relative, only_dollar_crate, plain, string_paths,
    writes_use, Chain, MAX_DEPTH,
};

/// A `macro_rules!` definition. Its expansion stays in this crate, so its body is read as code
/// of the file: a path is an edge, and a crate name in any token is checked by the net. An
/// exported macro expands in other crates too, and those edges are not in this file: UNKNOWN.
pub(super) fn macro_rules(walker: &mut Walker<'_>, node: &ItemMacro) {
    let span = node
        .mac
        .path
        .segments
        .first()
        .map_or(Span::call_site(), |s| s.ident.span());
    let name = node.ident.as_ref().map_or(String::new(), plain);
    let exported = node
        .attrs
        .iter()
        .any(|attr| attr.path().is_ident("macro_export"));
    let tokens: Vec<_> = node.mac.tokens.clone().into_iter().collect();
    let bodies: TokenStream = arms(&tokens)
        .map(|(_, body)| TokenTree::Group(body.clone()))
        .collect();
    // The reasons below belong to each call in this crate; an exported macro may get one more.
    let first_unknown = walker.out.concerns.len();
    net::walk(bodies.clone(), &mut walker.out.mentioned);
    let relative = names_relative(bodies.clone());
    if relative {
        let reason = format!(
            "The macro_rules! definition {name} names crate, super or self: the scan does not know where it expands"
        );
        concern(walker, reason, span);
    }
    walker.in_macro = Some(name.clone());
    let (mut calls, mut methods) = (BTreeSet::new(), BTreeSet::new());
    let mut members = BTreeSet::new();
    definition_names(bodies.clone(), 0, &mut calls, &mut methods, &mut members);
    let mut found = Vec::new();
    let strings = string_paths(bodies.clone(), 0, &mut found);
    let mut portable = exported
        && !relative
        && only_dollar_crate(bodies.clone(), 0)
        && calls.iter().all(|call| {
            *call == name
                || std_macros::has(call.as_str(), std_macros::NO_BIND)
                || std_macros::has(call.as_str(), std_macros::PLACE_EXPRESSION)
        });
    match chains(bodies).filter(|_| strings.is_some()) {
        Some(more) => {
            found.extend(more);
            let from_crate = |chain: &Chain| chain.names.first().is_some_and(|n| n == "crate");
            portable &= found.iter().all(from_crate);
            walker.refer_chains(found, &Via::Path);
        }
        None => concern(
            walker,
            format!("The macro_rules! definition {name} is nested too deep to read"),
            span,
        ),
    }
    walker.in_macro = None;
    let unknowns: Vec<String> = (walker.out.concerns.iter().skip(first_unknown))
        .map(|concern| concern.reason.clone())
        .collect();
    // AD-614: an exported macro expands in other crates. Only a portable body names the same
    // edges there: its calls in other crates take them. Any other one is UNKNOWN here.
    portable &= unknowns.is_empty();
    if exported && !portable {
        let reason =
            format!("The macro_rules! definition {name} is exported: it expands in other crates");
        concern(walker, reason, span);
    }
    // A macro of a function body is scoped to the rest of that body. An exported one is also
    // a path at the crate root, so it stays crate-wide.
    let from = walker.site(span);
    let local = walker
        .block_ends
        .last()
        .filter(|_| !exported)
        .map(|until| Local {
            from: (from.line, from.column),
            until: *until,
        });
    walker.out.macro_defs.push(MacroDef {
        name,
        id: walker.out.macro_defs.len(),
        calls,
        methods,
        members,
        unknowns,
        local,
        item_level: item_level(&tokens),
        portable,
    });
}

/// The facts of one macro call that the walk reads at its place.
/// A nested call keeps its full path even when the outer call cannot be placed (#1371).
fn read_arguments(
    call: &mut MacroCall,
    stream: TokenStream,
    depth: usize,
    paths: &mut BTreeSet<(bool, Vec<String>)>,
) {
    if depth > MAX_DEPTH {
        call.public.unknown_item();
        return;
    }
    let tokens: Vec<_> = stream.into_iter().collect();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Group(group) => read_arguments(call, group.stream(), depth + 1, paths),
            TokenTree::Ident(word) => {
                call.idents.insert(plain(word));
                if word == "pub" {
                    call.public.visibility(&tokens, at);
                }
                if called(tokens.get(at + 1), tokens.get(at + 2)) {
                    paths.insert(path_before(&tokens, at));
                }
            }
            _ => {}
        }
    }
}

pub(super) fn macro_call(walker: &mut Walker<'_>, node: &Macro) {
    let Some(name) = node.path.segments.last().map(|s| plain(&s.ident)) else {
        return;
    };
    let span = node
        .path
        .segments
        .first()
        .map_or(Span::call_site(), |s| s.ident.span());
    let local = node.path.segments.len() == 1
        || node.path.segments.first().is_some_and(|first| {
            ["crate", "self", "super"].contains(&first.ident.to_string().as_str())
        });
    let site = walker.site(span);
    let module_level = walker.blocks() == 0 && matches!(walker.holder, Holder::Module);
    let mut call = MacroCall {
        name: name.clone(),
        site,
        placed: local,
        fills: module_level,
        writes_use: writes_use(node.tokens.clone(), 0),
        path: node.path.segments.iter().map(|s| plain(&s.ident)).collect(),
        idents: BTreeSet::new(),
        scope: walker.inline.clone(),
        block: walker.blocks() > 0,
        prelude: walker.tools,
        absolute: node.path.leading_colon.is_some(),
        writes_impl: holds_impl(node.tokens.clone()),
        public: crate::macro_public::CallTokens {
            head: crate::macro_public::head(node.tokens.clone()),
            ..Default::default()
        },
    };
    let mut paths = BTreeSet::new();
    read_arguments(&mut call, node.tokens.clone(), 0, &mut paths);
    // AD-614: a silent or expression macro of `std`, by its plain name, with only such macros in
    // its tokens, reads no string as a path. A macro of the file of that name is not `std`.
    let std_only = |name: &str| {
        std_macros::has(name, std_macros::NO_BIND)
            || std_macros::has(name, std_macros::PLACE_EXPRESSION)
    };
    let local = |name: &str| walker.out.macro_defs.iter().any(|def| def.name == name);
    let plain_strings = !call.absolute
        && call.path.len() == 1
        && std_only(&name)
        && !local(&name)
        && paths.iter().all(|(absolute, path)| {
            !absolute && matches!(path.as_slice(), [inner] if std_only(inner) && !local(inner))
        });
    let hidden = paths.into_iter().map(|(absolute, path)| MacroCall {
        name: path.last().cloned().unwrap_or_default(),
        placed: false,
        absolute,
        path,
        ..call.clone()
    });
    let changes_scope = call.writes_use;
    let plain_tokens = !call.idents.contains("macro_rules")
        && walker
            .out
            .plain
            .contains(&(call.site.line, call.site.column));
    let before = walker.out.macro_calls.len();
    walker.out.macro_calls.extend(hidden);
    let references = chains(node.tokens.clone());
    walker.out.tally.hidden += walker.out.macro_calls.len() - before;
    if !plant::lose("call") {
        walker.out.macro_calls.push(call);
    }
    if name == "include" {
        let path = node.parse_body::<syn::LitStr>().ok();
        let site = walker.site(span);
        (walker.out.includes).push((path.map(|path| path.value()), site));
        concern(
            walker,
            "The macro include! adds code that the scan does not read".to_owned(),
            span,
        );
        return;
    }
    if plain_strings && references.is_some() {
        net::walk_code(node.tokens.clone(), &mut walker.out.mentioned);
    } else {
        net::walk(node.tokens.clone(), &mut walker.out.mentioned);
    }
    let Some(mut found) = references else {
        concern(
            walker,
            format!("The macro {name}! is nested too deep to read"),
            span,
        );
        return;
    };
    found.retain(|chain| !chain.metavariable);
    if plain_tokens {
        walker.out.plain.extend(
            found
                .iter()
                .filter(|chain| !changes_scope || chain.names.first().is_some_and(|n| n == "crate"))
                .filter_map(|chain| crate::site::coordinates(chain.span.start())),
        );
    }
    walker.refer_chains(found, &Via::Path);
}
