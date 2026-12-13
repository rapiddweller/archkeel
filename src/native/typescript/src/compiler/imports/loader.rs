// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Identify written CommonJS loader calls and values that escape a direct call.

use tsrs_ast::{
    Kind, Node, NodeFlags, OuterExpressionKinds, is_declaration_name_or_import_property_name,
    is_outer_expression, is_string_literal_like, skip_outer_expressions,
};
use tsrs_core::P;

pub(super) fn root(callee: P<Node>) -> Option<P<Node>> {
    let callee = unwrap(callee);
    if is_ident(callee, "require") {
        return Some(callee);
    }
    let (parent, name) = member(callee)?;
    (name == "require" && is_ident(unwrap(parent), "module")).then(|| unwrap(parent))
}

pub(super) fn escape(node: P<Node>) -> Option<P<Node>> {
    // The tag name of `@module` is an identifier of the JSDoc, not a use of the loader.
    if node.kind() != Kind::Identifier
        || !matches!(node.text(), "require" | "module")
        || node.flags().contains(NodeFlags::JSDoc)
    {
        return None;
    }
    if is_declaration_name_or_import_property_name(node) {
        return None;
    }
    let outer = enclosing(node);
    let parent = outer.parent()?;
    if is_member_name(parent, node) || observes_type_or_truthiness(parent, outer) {
        return None;
    }
    if node.text() == "require" {
        return (!is_direct_call(parent, outer)).then_some(node);
    }
    // Reading other module properties leaves the loader inside the module object.
    if let Some((object, name)) = member(parent).filter(|(object, _)| *object == outer) {
        if name != "require" {
            return None;
        }
        let access = enclosing(parent);
        return (!access
            .parent()
            .is_some_and(|parent| is_direct_call(parent, access)))
        .then_some(unwrap(object));
    }
    Some(node)
}

pub(super) fn escape_access(binding: P<Node>) -> P<Node> {
    let outer = enclosing(binding);
    outer
        .parent()
        .filter(|parent| {
            parent.kind() == Kind::ElementAccessExpression
                && parent.as_element_access_expression().expression() == outer
        })
        .unwrap_or(binding)
}

fn observes_type_or_truthiness(parent: P<Node>, operand: P<Node>) -> bool {
    match parent.kind() {
        Kind::TypeOfExpression => true,
        Kind::BinaryExpression => {
            let expression = parent.as_binary_expression();
            // The left operand can be returned only when falsy, so it cannot return a loader.
            expression.operator_token.kind() == Kind::AmpersandAmpersandToken
                && expression.left == operand
        }
        _ => false,
    }
}

pub(super) fn could_create_loader(call: P<Node>) -> bool {
    let outer = enclosing(call);
    let Some(parent) = outer.parent() else {
        return true;
    };
    if parent.kind() == Kind::ExpressionStatement {
        return false;
    }
    if let Some((object, name)) = member(parent).filter(|(object, _)| *object == outer) {
        return name == "createRequire" && object == outer;
    }
    true
}

pub(super) fn unwrap(node: P<Node>) -> P<Node> {
    skip_outer_expressions(node, OuterExpressionKinds::All)
}

pub(super) fn member(node: P<Node>) -> Option<(P<Node>, &'static str)> {
    match node.kind() {
        Kind::PropertyAccessExpression => {
            let access = node.as_property_access_expression();
            Some((access.expression(), access.name().text()))
        }
        Kind::ElementAccessExpression => {
            let access = node.as_element_access_expression();
            let argument = unwrap(access.argument_expression);
            is_string_literal_like(argument).then(|| (access.expression(), argument.text()))
        }
        _ => None,
    }
}

fn is_ident(node: P<Node>, name: &str) -> bool {
    node.kind() == Kind::Identifier && node.text() == name
}

fn enclosing(mut node: P<Node>) -> P<Node> {
    while let Some(parent) = node
        .parent()
        .filter(|&parent| is_outer_expression(parent, OuterExpressionKinds::All))
    {
        if parent.expression() != Some(node) {
            break;
        }
        node = parent;
    }
    node
}

fn is_direct_call(node: P<Node>, callee: P<Node>) -> bool {
    node.kind() == Kind::CallExpression && node.as_call_expression().expression() == callee
}

fn is_member_name(parent: P<Node>, name: P<Node>) -> bool {
    parent.kind() == Kind::PropertyAccessExpression
        && parent.as_property_access_expression().name() == name
}
