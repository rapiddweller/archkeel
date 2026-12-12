// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Statically identified test registrations with inline callbacks.

use tree_sitter::Node;

use crate::source::{Source, Span};
use crate::tree::nodes::named_children;

/// A written top-level call whose callee still needs proof from the import resolver.
#[derive(Clone, Debug)]
pub(crate) struct Callback {
    pub(crate) callee: String,
    pub(crate) title: String,
    pub(crate) span: Span,
}

pub(crate) fn read(root: Node<'_>, source: &Source<'_>) -> Vec<Callback> {
    named_children(root)
        .into_iter()
        .filter_map(|statement| registration(statement, source).map(|(callback, _)| callback))
        .collect()
}

pub(crate) fn registration<'tree>(
    statement: Node<'tree>,
    source: &Source<'_>,
) -> Option<(Callback, Node<'tree>)> {
    if statement.kind() != "expression_statement" {
        return None;
    }
    let call = statement.named_child(0)?;
    if call.kind() != "call_expression" {
        return None;
    }
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "identifier" {
        return None;
    }
    let args = named_children(call.child_by_field_name("arguments")?);
    let [title, body] = args.as_slice() else {
        return None;
    };
    if !matches!(body.kind(), "arrow_function" | "function_expression") {
        return None;
    }
    let title = crate::references::literal(Some(*title), source)?;
    Some((
        Callback {
            callee: source.text(callee),
            title,
            span: source.span(*body, None),
        },
        *body,
    ))
}
