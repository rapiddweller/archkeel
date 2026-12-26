// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute a written call to its caller and, when proved, its target.

use std::collections::HashMap;

use tsrs_ast::{Kind, Node, SourceFile, Symbol};
use tsrs_checker::{Checker, TypeFlags};
use tsrs_core::P;
use tsrs_scanner::get_token_pos_of_node;

use super::model::{Call, Citation, Declaration, Record, Unresolved};
use super::session::{inline_function, is_const, unalias};
use crate::compiler::inputs::Result;
use crate::compiler::location::{Place, place, place_at, text};
use crate::compiler::project::Project;

/// The code that runs a call: the file when it loads, or a recorded definition.
#[derive(Clone, Copy)]
pub(super) enum Caller {
    File,
    Definition(usize),
}

pub(super) struct Pending {
    pub(super) source: P<SourceFile>,
    pub(super) node: P<Node>,
    pub(super) caller: Caller,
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
            // Admission links a compiler target only between functions and methods.
            let (caller, linked) = match site.caller {
                Caller::File => (None, false),
                Caller::Definition(row) => match symbols.get(row) {
                    Some(Declaration {
                        declaration: Citation::Span(caller),
                        record,
                        ..
                    }) => (
                        Some(caller.clone()),
                        matches!(record, Record::Function(_) | Record::Method(_)),
                    ),
                    _ => return Err("TypeScript call has no caller location".into()),
                },
            };
            calls.push(collect_site(&mut checker, anchors, site, caller, linked)?);
        }
    }
    Ok(())
}

fn collect_site(
    checker: &mut Checker,
    anchors: &HashMap<P<Node>, Place>,
    pending: &Pending,
    caller: Option<Place>,
    linked: bool,
) -> Result<Call> {
    let node = pending.node;
    let expression = node
        .expression()
        .ok_or("TypeScript call has no callee expression")?;
    let symbol = value_symbol(checker, expression);
    let import_site = if expression.kind() == Kind::Identifier {
        symbol
            .ok()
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
    let outcome = match symbol {
        Ok(symbol) => target(checker, anchors, node, expression, symbol),
        Err(cause) => Err(cause),
    };
    let (target, unresolved) = match outcome {
        Ok(_) if !linked => (None, Some(Unresolved::OutsideFunction)),
        Ok(place) => (Some(place), None),
        Err(cause) => (None, Some(cause)),
    };
    Ok(Call {
        caller,
        target,
        unresolved,
        site: place_at(node, opening)?,
        expression: text(expression)?,
        import_site,
    })
}

fn value_symbol(
    checker: &mut Checker,
    mut expression: P<Node>,
) -> std::result::Result<P<Symbol>, Unresolved> {
    let symbol = checker
        .get_symbol_at_location_exported(expression)
        .ok_or(Unresolved::NoSymbol)?;
    if checker.get_type_only_alias_declaration(symbol).is_some() {
        return Err(Unresolved::TypeOnlyBinding);
    }
    while tsrs_ast::is_access_expression(expression) {
        expression = expression.expression().ok_or(Unresolved::NoSymbol)?;
        if checker
            .get_symbol_at_location_exported(expression)
            .is_some_and(|receiver| checker.get_type_only_alias_declaration(receiver).is_some())
        {
            return Err(Unresolved::TypeOnlyBinding);
        }
    }
    Ok(symbol)
}

fn target(
    checker: &mut Checker,
    anchors: &HashMap<P<Node>, Place>,
    call: P<Node>,
    expression: P<Node>,
    symbol: P<Symbol>,
) -> std::result::Result<Place, Unresolved> {
    let type_ = checker.get_type_at_location(expression);
    if type_
        .flags()
        .intersects(TypeFlags::Any | TypeFlags::Unknown | TypeFlags::Union)
    {
        return Err(Unresolved::UntypedCallee);
    }
    let signature = checker
        .get_resolved_signature_exported(call)
        .declaration()
        .ok_or(Unresolved::NoSignature)?;
    let written_declarations = unalias(checker, symbol).declarations();
    let mut declarations = written_declarations;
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
        let parent = signature.parent().ok_or(Unresolved::ConstructorMismatch)?;
        if signature.kind() != Kind::Constructor || !declarations.contains(&parent) {
            return Err(Unresolved::ConstructorMismatch);
        }
        declarations = parent.members();
    } else if !declarations
        .iter()
        .any(|&node| declares_signature(node, signature))
    {
        if expression.kind() != Kind::Identifier {
            return Err(Unresolved::SignatureNotInSymbol);
        }
        return const_callable(checker, written_declarations)
            .and_then(|node| anchors.get(&node))
            .cloned()
            .ok_or(Unresolved::SignatureNotInSymbol);
    }
    let mut places = declarations
        .iter()
        .filter(|n| !constructor || n.kind() == Kind::Constructor)
        .filter_map(|n| anchors.get(n));
    let place = places.next().ok_or(Unresolved::TargetNotIndexed)?;
    if places.next().is_some() {
        return Err(Unresolved::AmbiguousTarget);
    }
    Ok(place.clone())
}

// A callable type can supply the signature without naming the function value.
fn const_callable(checker: &mut Checker, declarations: &[P<Node>]) -> Option<P<Node>> {
    let [binding] = declarations else { return None };
    let initializer = const_initializer(*binding)?;
    match initializer.kind() {
        Kind::Identifier => {
            let declaration = identifier_declaration(checker, initializer)?;
            inline_function(Some(const_initializer(declaration)?))?;
            Some(declaration)
        }
        Kind::CallExpression if initializer.question_dot_token().is_none() => {
            let declaration = identifier_declaration(checker, initializer.expression()?)?;
            let factory =
                const_initializer(declaration).filter(|node| node.kind() == Kind::ArrowFunction)?;
            if factory
                .modifier_flags()
                .contains(tsrs_ast::ModifierFlags::Async)
                || checker
                    .get_resolved_signature_exported(initializer)
                    .declaration()
                    != Some(factory)
            {
                return None;
            }
            returned_function(factory.body()?)
        }
        _ => inline_function(Some(initializer)).map(|_| *binding),
    }
}

fn const_initializer(binding: P<Node>) -> Option<P<Node>> {
    if binding.kind() != Kind::VariableDeclaration || !is_const(binding) {
        return None;
    }
    binding.initializer()
}

fn identifier_declaration(checker: &mut Checker, name: P<Node>) -> Option<P<Node>> {
    if name.kind() != Kind::Identifier {
        return None;
    }
    let symbol = value_symbol(checker, name).ok()?;
    let [declaration] = unalias(checker, symbol).declarations() else {
        return None;
    };
    Some(*declaration)
}

fn returned_function(body: P<Node>) -> Option<P<Node>> {
    if body.kind() != Kind::Block {
        return inline_function(Some(body));
    }
    let [prefix @ .., ret] = body.statements() else {
        return None;
    };
    if ret.kind() != Kind::ReturnStatement
        || !prefix.iter().all(|node| {
            matches!(
                node.kind(),
                Kind::VariableStatement | Kind::ExpressionStatement
            )
        })
    {
        return None;
    }
    inline_function(ret.expression())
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
