// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written forms that an import link reads: types written in full and names that can hide them.

use std::ops::Range;

use archkeel_syntax_inventory::Declaration as Item;
use tree_sitter::Node;

/// What an import can hide. A single static import writes the name of a field or a member type.
/// An import on demand can bring any type or field name. A comment in a single-type import hides
/// the written simple name from the inventory, which reads the import as text.
pub(crate) fn import_hiding(node: Node<'_>, is_static: bool, wildcard: bool) -> Option<Item> {
    let mut cursor = node.walk();
    let written = node
        .named_children(&mut cursor)
        .find(|child| matches!(child.kind(), "scoped_identifier" | "identifier"))?;
    if wildcard {
        return Some(Item::ImportOnDemand(written.byte_range()));
    }
    let name = written.child_by_field_name("name").unwrap_or(written);
    (is_static || has_comment(written)).then(|| Item::HiddenName(name.byte_range()))
}

/// A type written in full where only a type can stand. In an expression, a variable can hide the
/// package.
pub(crate) fn qualified_type(node: Node<'_>) -> Option<Item> {
    matches!(node.kind(), "scoped_type_identifier" | "scoped_identifier")
        .then(|| Item::QualifiedType(node.byte_range()))
}

/// The type of a static import or of an import on demand, which can name a package instead.
pub(crate) fn imported_type(node: Node<'_>, is_static: bool, wildcard: bool) -> Option<Item> {
    let mut cursor = node.walk();
    let written = node
        .named_children(&mut cursor)
        .find(|child| child.kind() == "scoped_identifier")?;
    let named = match (is_static, wildcard) {
        (_, true) => written,
        (true, false) => written.child_by_field_name("scope")?,
        (false, false) => return None,
    };
    Some(Item::TypeImport(named.byte_range()))
}

fn has_comment(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let children: Vec<_> = node.children(&mut cursor).collect();
    children
        .into_iter()
        .any(|child| child.kind().ends_with("comment") || has_comment(child))
}

/// The names that a variable, parameter, enum constant, pattern or type parameter at `node`
/// declares. Each can hide a type of the same name. Read from the declaring node: `parent()`
/// searches from the root, which is too slow for each node.
pub(crate) fn hiding(node: Node<'_>) -> Vec<Range<usize>> {
    let named = |field| {
        node.child_by_field_name(field)
            .filter(|name| name.kind() == "identifier")
            .map(|name| vec![name.byte_range()])
            .unwrap_or_default()
    };
    let children = |kind| {
        let mut cursor = node.walk();
        let found: Vec<_> = node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == kind)
            .map(|child| child.byte_range())
            .collect();
        found
    };
    match node.kind() {
        "catch_formal_parameter"
        | "enhanced_for_statement"
        | "enum_constant"
        | "formal_parameter"
        | "instanceof_expression"
        | "resource"
        | "variable_declarator" => named("name"),
        "lambda_expression" => named("parameters"),
        "inferred_parameters" | "type_pattern" | "record_pattern_component" => {
            children("identifier")
        }
        "type_parameter" => children("type_identifier"),
        _ => Vec::new(),
    }
}
