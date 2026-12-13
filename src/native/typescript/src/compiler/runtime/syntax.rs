// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Inspect the expression forms shared by runtime classifiers.

use tsrs_ast::{Kind, Node, OuterExpressionKinds, is_string_literal_like, skip_outer_expressions};
use tsrs_core::P;

pub(super) fn unwrap(node: P<Node>) -> P<Node> {
    skip_outer_expressions(
        node,
        OuterExpressionKinds::Parentheses | OuterExpressionKinds::Assertions,
    )
}

pub(super) fn of_kind(node: Option<P<Node>>, kind: Kind) -> Option<P<Node>> {
    node.filter(|n| n.kind() == kind)
}

pub(super) fn identifier(node: P<Node>) -> Option<&'static str> {
    (node.kind() == Kind::Identifier).then(|| node.text())
}

pub(super) fn member(node: P<Node>) -> Option<&'static str> {
    match node.kind() {
        Kind::PropertyAccessExpression => node.name().map(|name| name.text()),
        Kind::ElementAccessExpression => {
            let argument = node.as_element_access_expression().argument_expression();
            is_string_literal_like(argument).then(|| argument.text())
        }
        _ => None,
    }
}

pub(super) fn receiver(node: P<Node>) -> Option<P<Node>> {
    match node.kind() {
        Kind::PropertyAccessExpression | Kind::ElementAccessExpression => {
            node.expression().map(unwrap)
        }
        _ => None,
    }
}
