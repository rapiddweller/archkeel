// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Global-object references and exact runtime-site anchors for TypeScript outside forms.

use archkeel_facts::data::{OperationAnchor, RuntimeSite};
use tree_sitter::Node;

use crate::outside_names::all_nodes;
use crate::source::{Source, Span};

/// Global-object references whose effect the collector does not resolve.
pub(crate) fn global_accesses(
    root: Node,
    bytes: &[u8],
    covered: impl Fn(&Node) -> bool,
) -> Vec<Span> {
    let source = Source::new(bytes);
    all_nodes(root)
        .into_iter()
        .filter(|node| {
            node.kind() == "identifier"
                && matches!(
                    node.utf8_text(bytes),
                    Ok("globalThis" | "window" | "self" | "global")
                )
                && !covered(node)
        })
        .map(|node| source.span(node, None))
        .collect()
}

pub(crate) fn runtime_site(
    root: Node,
    span: &Span,
    bytes: &[u8],
    path: &str,
) -> Option<RuntimeSite> {
    let expression = std::str::from_utf8(bytes.get(span.bytes.clone())?)
        .ok()?
        .trim();
    let item = enclosing_item(root, span, bytes)?;
    let anchor = OperationAnchor::of(&item, expression)?;
    RuntimeSite::exact(path, "", anchor, expression)
}

fn enclosing_item(root: Node, span: &Span, bytes: &[u8]) -> Option<String> {
    let node = root.descendant_for_byte_range(span.bytes.start, span.bytes.end)?;
    let mut items = Vec::new();
    let mut parent = Some(node);
    while let Some(node) = parent {
        parent = node.parent();
        let kind = node.kind();
        if matches!(
            kind,
            "class_declaration"
                | "class"
                | "function_declaration"
                | "function_expression"
                | "generator_function"
                | "generator_function_declaration"
                | "method_definition"
                | "arrow_function"
                | "internal_module"
        ) {
            let name = node.child_by_field_name("name").or_else(|| {
                parent
                    .filter(|node| matches!(node.kind(), "variable_declarator"))
                    .and_then(|node| node.child_by_field_name("name"))
            });
            let name = name
                .and_then(|node| node.utf8_text(bytes).ok())
                .unwrap_or("");
            items.push((kind, name));
        }
    }
    items.reverse();
    serde_json::to_string(&items).ok()
}
