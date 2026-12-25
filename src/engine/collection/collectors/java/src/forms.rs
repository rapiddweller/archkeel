// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written forms that a call link reads: supertypes, parameters, call forms and hiding names.

use std::ops::Range;

use archkeel_syntax_inventory::{CallForm, Parameters};
use tree_sitter::Node;

/// The written supertype names without type arguments. An enum and an annotation type extend a
/// library type that no scan shows.
pub(crate) fn supertypes(node: Node<'_>) -> Option<Vec<Range<usize>>> {
    if matches!(
        node.kind(),
        "enum_declaration" | "annotation_type_declaration"
    ) {
        return None;
    }
    let mut written = Vec::new();
    let mut cursor = node.walk();
    for clause in node.children(&mut cursor).filter(|clause| {
        matches!(
            clause.kind(),
            "superclass" | "super_interfaces" | "extends_interfaces"
        )
    }) {
        let mut inner = clause.walk();
        for child in clause.named_children(&mut inner) {
            let mut list = child.walk();
            match child.kind() {
                "type_list" => written.extend(child.named_children(&mut list).map(type_name)),
                kind if kind.ends_with("comment") => {}
                _ => written.push(type_name(child)),
            }
        }
    }
    Some(written)
}

fn type_name(node: Node<'_>) -> Range<usize> {
    match node.kind() {
        "generic_type" => node.named_child(0).unwrap_or(node).byte_range(),
        _ => node.byte_range(),
    }
}

/// The written parameters. A compact constructor and an annotation element write no list.
pub(crate) fn parameters(node: Node<'_>) -> Option<Parameters> {
    let list = node.child_by_field_name("parameters")?;
    let mut cursor = list.walk();
    let written: Vec<_> = list
        .named_children(&mut cursor)
        .filter(|p| matches!(p.kind(), "formal_parameter" | "spread_parameter"))
        .collect();
    Some(Parameters {
        count: written.len(),
        variable: written
            .last()
            .is_some_and(|p| p.kind() == "spread_parameter"),
    })
}

/// The form of a call whose written names can decide its declaration.
pub(crate) fn call_form(node: Node<'_>) -> Option<CallForm> {
    let mut cursor = node.walk();
    let arguments = node
        .child_by_field_name("arguments")?
        .named_children(&mut cursor)
        .filter(|argument| !matches!(argument.kind(), "line_comment" | "block_comment"))
        .count();
    // `super.m()` writes `super` as a child without a field name. A class body is anonymous.
    let other = node
        .named_children(&mut cursor)
        .any(|c| matches!(c.kind(), "super" | "class_body"));
    if other || node.child_by_field_name("type_arguments").is_some() {
        return None;
    }
    let object = node.child_by_field_name("object");
    match (node.kind(), object.map(|object| object.kind())) {
        ("method_invocation", None) => Some(CallForm::Bare(arguments)),
        ("method_invocation", Some("this")) => Some(CallForm::This(arguments)),
        ("method_invocation", Some("identifier")) => {
            Some(CallForm::Type(object?.byte_range(), arguments))
        }
        ("explicit_constructor_invocation", _)
            if node.child_by_field_name("constructor")?.kind() == "this" =>
        {
            Some(CallForm::ThisConstructor(arguments))
        }
        // `outer.new T()` starts with its outer instance, not with `new`.
        ("object_creation_expression", _)
            if node.child(0)?.kind() == "new" && simple(node.child_by_field_name("type")?) =>
        {
            Some(CallForm::New(arguments))
        }
        _ => None,
    }
}

fn simple(written: Node<'_>) -> bool {
    let bare = match written.kind() {
        "generic_type" => written.named_child(0),
        _ => Some(written),
    };
    bare.is_some_and(|bare| bare.kind() == "type_identifier")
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
