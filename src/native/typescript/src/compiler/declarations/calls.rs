// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute a written call to its caller and, when proved, its target.

use std::collections::HashMap;

use serde::Serialize;
use tsrs_ast::{Kind, Node, SourceFile, Symbol};
use tsrs_checker::{Checker, TypeFlags};
use tsrs_core::P;
use tsrs_scanner::get_token_pos_of_node;

use super::{Citation, Declaration, is_const, unalias};
use crate::compiler::{Place, Project, Result, place, place_at, text};

pub(super) struct Pending {
    pub(super) source: P<SourceFile>,
    pub(super) node: P<Node>,
    pub(super) caller: usize,
}

#[derive(Serialize)]
pub(super) struct Call {
    caller: Place,
    target: Option<Place>,
    site: Place,
    expression: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    import_site: Option<Place>,
}

pub(super) fn collect(
    project: &Project<'_>,
    anchors: &HashMap<P<Node>, Place>,
    pending: Vec<Pending>,
    symbols: &[Declaration],
    calls: &mut Vec<Call>,
) -> Result<()> {
    for batch in pending.chunk_by(|a, b| a.source == b.source) {
        let Some(first) = batch.first() else { continue };
        let mut checker = project
            .program
            .get_type_checker_for_file_exclusive(project.context, first.source);
        for site in batch {
            if project.context.is_canceled() {
                return Err("TypeScript call collection timed out".into());
            }
            let Some(Citation::Span(caller)) = symbols.get(site.caller).map(|row| &row.declaration)
            else {
                return Err("TypeScript call has no caller location".into());
            };
            calls.push(collect_site(&mut checker, anchors, site, caller.clone())?);
        }
    }
    Ok(())
}

fn collect_site(
    checker: &mut Checker,
    anchors: &HashMap<P<Node>, Place>,
    pending: &Pending,
    caller: Place,
) -> Result<Call> {
    let node = pending.node;
    let expression = node
        .expression()
        .ok_or("TypeScript call has no callee expression")?;
    let symbol = value_symbol(checker, expression);
    let import_site = if expression.kind() == Kind::Identifier {
        symbol
            .and_then(|symbol| match symbol.declarations() {
                [specifier] if specifier.kind() == Kind::ImportSpecifier => {
                    specifier.parent()?.parent()?.parent()
                }
                _ => None,
            })
            .map(place)
            .transpose()?
    } else {
        None
    };
    // The argument list starts just after the opening parenthesis. It separates chained call sites.
    let opening = node
        .argument_list()
        .and_then(|list| list.pos().source_offset()?.checked_sub(1))
        .filter(|&offset| {
            usize::try_from(offset)
                .is_ok_and(|at| pending.source.text().as_bytes().get(at) == Some(&b'('))
        })
        .unwrap_or_else(|| get_token_pos_of_node(expression, pending.source, false));
    Ok(Call {
        caller,
        target: symbol.and_then(|s| target(checker, anchors, node, expression, s)),
        site: place_at(node, opening)?,
        expression: text(expression)?,
        import_site,
    })
}

fn value_symbol(checker: &mut Checker, mut expression: P<Node>) -> Option<P<Symbol>> {
    let symbol = checker.get_symbol_at_location_exported(expression)?;
    if checker.get_type_only_alias_declaration(symbol).is_some() {
        return None;
    }
    while matches!(
        expression.kind(),
        Kind::PropertyAccessExpression | Kind::ElementAccessExpression
    ) {
        expression = expression.expression()?;
        if checker
            .get_symbol_at_location_exported(expression)
            .is_some_and(|receiver| checker.get_type_only_alias_declaration(receiver).is_some())
        {
            return None;
        }
    }
    Some(symbol)
}

fn target(
    checker: &mut Checker,
    anchors: &HashMap<P<Node>, Place>,
    call: P<Node>,
    expression: P<Node>,
    symbol: P<Symbol>,
) -> Option<Place> {
    let type_ = checker.get_type_at_location(expression);
    if type_
        .flags()
        .intersects(TypeFlags::Any | TypeFlags::Unknown | TypeFlags::Union)
    {
        return None;
    }
    let signature = checker
        .get_resolved_signature_exported(call)
        .declaration()?;
    let mut declarations = unalias(checker, symbol).declarations();
    if let [alias] = declarations
        && alias.kind() == Kind::VariableDeclaration
        && alias.type_node().is_none()
        && is_const(*alias)
        && let Some(initializer) = alias
            .initializer()
            .filter(|n| matches!(n.kind(), Kind::Identifier | Kind::PropertyAccessExpression))
    {
        let target_symbol = value_symbol(checker, initializer)?;
        declarations = unalias(checker, target_symbol).declarations();
    }
    let constructor = call.kind() == Kind::NewExpression;
    if constructor {
        let parent = signature.parent()?;
        if signature.kind() != Kind::Constructor || !declarations.contains(&parent) {
            return None;
        }
        declarations = parent.members();
    } else if !declarations
        .iter()
        .any(|&node| declares_signature(node, signature))
    {
        return None;
    }
    let mut places = declarations
        .iter()
        .filter(|n| !constructor || n.kind() == Kind::Constructor)
        .filter_map(|n| anchors.get(n));
    let place = places.next()?;
    places.next().is_none().then(|| place.clone())
}

fn declares_signature(node: P<Node>, signature: P<Node>) -> bool {
    node == signature
        || (matches!(
            node.kind(),
            Kind::VariableDeclaration
                | Kind::PropertyDeclaration
                | Kind::PropertyAssignment
                | Kind::Parameter
                | Kind::BindingElement
        ) && node.initializer() == Some(signature))
}
