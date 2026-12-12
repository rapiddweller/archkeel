// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Statically identified test registrations with inline callbacks.

use std::collections::{BTreeMap, HashMap};
use tree_sitter::Node;

use crate::source::{Source, Span};
use crate::tree::nodes::named_children;

pub(crate) fn framework(package: &str) -> bool {
    matches!(package, "vitest" | "@jest/globals")
}

/// The package manifest can identify a written runner registration before installation.
/// The import itself still has its original unresolved target and gap.
pub(crate) fn declared(manifest: &crate::manifest::Json, package: &str) -> bool {
    ["dependencies", "devDependencies"].iter().any(|key| {
        manifest
            .get(*key)
            .and_then(|field| field.get(package))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|version| {
                !version.is_empty() && version.as_bytes()[0].is_ascii_digit()
                    || version
                        .strip_prefix(['^', '~'])
                        .is_some_and(|tail| tail.starts_with(|c: char| c.is_ascii_digit()))
            })
    })
}

/// A written top-level call whose callee still needs proof from the import resolver.
#[derive(Clone, Debug)]
pub(crate) struct Callback {
    pub(crate) callee: String,
    pub(crate) title: String,
    pub(crate) name: String,
    pub(crate) span: Span,
}

pub(crate) type Registrations<'a> = BTreeMap<usize, (Callback, Node<'a>)>;

pub(crate) fn read<'a>(root: Node<'a>, source: &Source<'_>) -> Registrations<'a> {
    let mut found: Registrations<'_> = named_children(root)
        .into_iter()
        .filter_map(|stmt| Some((stmt.start_byte(), registration(stmt, source)?)))
        .collect();
    let mut counts = HashMap::new();
    for (callback, _) in found.values() {
        *counts.entry(callback.title.clone()).or_insert(0) += 1;
    }
    // A qualified name cannot contain a literal dot in its final segment.
    // Keep existing unique names stable and separate repeated registrations by site.
    for (callback, _) in found.values_mut() {
        if counts[&callback.title] > 1 {
            callback.name = format!(
                "{} [test {}:{}]",
                callback.name, callback.span.line, callback.span.column
            );
        }
    }
    found
}

fn registration<'tree>(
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
            name: title.replace('%', "%25").replace('.', "%2E"),
            title,
            span: source.span(*body, None),
        },
        *body,
    ))
}
