// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written forms that a call link reads: supertypes, parameters, call forms and hiding names.

use std::ops::Range;

use archkeel_syntax_inventory::{Access, CallForm, Declaration as Item, Modifiers, Parameters};
use tree_sitter::Node;

use crate::receivers::{Receiver, Variables};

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

/// The record components. Each one declares an accessor method that no source shows.
pub(crate) fn accessors(node: Node<'_>) -> Vec<Range<usize>> {
    let Some(list) = node
        .child_by_field_name("parameters")
        .filter(|_| node.kind() == "record_declaration")
    else {
        return Vec::new();
    };
    let mut cursor = list.walk();
    let components: Vec<_> = list.named_children(&mut cursor).collect();
    components
        .into_iter()
        .filter_map(|component| {
            let mut inner = component.walk();
            // A variable arity component writes its name in a declarator.
            let declarator = component
                .named_children(&mut inner)
                .find(|child| child.kind() == "variable_declarator");
            component
                .child_by_field_name("name")
                .or_else(|| declarator?.child_by_field_name("name"))
        })
        .map(|name| name.byte_range())
        .collect()
}

/// The written access and `static` modifiers of a method.
pub(crate) fn modifiers(node: Node<'_>) -> Modifiers {
    let mut cursor = node.walk();
    let written: Vec<&str> = node
        .children(&mut cursor)
        .find(|child| child.kind() == "modifiers")
        .map(|list| {
            let mut inner = list.walk();
            list.children(&mut inner).map(|word| word.kind()).collect()
        })
        .unwrap_or_default();
    let access = [
        ("private", Access::Private),
        ("protected", Access::Protected),
        ("public", Access::Public),
    ]
    .into_iter()
    .find(|(word, _)| written.contains(word))
    .map_or(Access::Package, |(_, access)| access);
    Modifiers {
        access,
        is_static: written.contains(&"static"),
    }
}

/// What an import can hide. A single static import writes the name of a field or a member type.
/// A static import on demand can bring any field name. A comment in a single-type import hides
/// the written simple name from the inventory, which reads the import as text.
pub(crate) fn import_hiding(node: Node<'_>, is_static: bool, wildcard: bool) -> Vec<Item> {
    let mut cursor = node.walk();
    let Some(written) = node
        .named_children(&mut cursor)
        .find(|child| matches!(child.kind(), "scoped_identifier" | "identifier"))
    else {
        return Vec::new();
    };
    if is_static && wildcard {
        return vec![Item::StaticImportOnDemand(written.byte_range())];
    }
    if wildcard {
        return vec![Item::ImportOnDemand(written.byte_range())];
    }
    let commented = has_comment(written);
    if !is_static && !commented {
        return Vec::new();
    }
    let name = written.child_by_field_name("name").unwrap_or(written);
    let mut found = vec![Item::HiddenName(name.byte_range())];
    // A comment hides the owner: the import counts by its name and decides no owner.
    if is_static {
        let kept = if commented { name } else { written };
        found.push(Item::StaticImport(kept.byte_range()));
    }
    found
}

/// A directive that names no target.
pub(crate) fn open_directive(name: Range<usize>, node: Node<'_>, source: &str) -> Item {
    Item::ImportGap(name, unresolved(node, source))
}

fn unresolved(node: Node<'_>, source: &str) -> String {
    format!("Unresolved directive {}", &source[node.byte_range()])
}

/// The type that an import names. An import on demand can name a package instead.
pub(crate) fn directive(
    node: Node<'_>,
    name: Range<usize>,
    (is_static, wildcard): (bool, bool),
    source: &str,
) -> Item {
    let mut cursor = node.walk();
    let written = node
        .named_children(&mut cursor)
        .find(|child| child.kind() == "scoped_identifier");
    let owner = written.and_then(|member| member.child_by_field_name("scope"));
    match (is_static, wildcard, written, owner) {
        (false, false, Some(_), _) => Item::Import(name),
        (_, true, Some(ty), _) | (true, false, _, Some(ty)) => {
            Item::TypeImport(ty.byte_range(), unresolved(node, source))
        }
        _ => open_directive(name, node, source),
    }
}

fn has_comment(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let children: Vec<_> = node.children(&mut cursor).collect();
    children
        .into_iter()
        .any(|child| child.kind().ends_with("comment") || has_comment(child))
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
pub(crate) fn call_form(node: Node<'_>, variables: &Variables, source: &str) -> Option<CallForm> {
    let mut cursor = node.walk();
    let arguments = node
        .child_by_field_name("arguments")?
        .named_children(&mut cursor)
        .filter(|argument| !matches!(argument.kind(), "line_comment" | "block_comment"))
        .count();
    // `super.m()` writes `super` as a child without a field name. A class body is anonymous.
    let kinds: Vec<_> = node.named_children(&mut cursor).map(|c| c.kind()).collect();
    if kinds.contains(&"super") {
        return None;
    }
    if kinds.contains(&"class_body") || node.child_by_field_name("type_arguments").is_some() {
        return Some(CallForm::Unread);
    }
    let object = node.child_by_field_name("object");
    match (node.kind(), object.map(|object| object.kind())) {
        ("method_invocation", None) => Some(CallForm::Bare(arguments)),
        ("method_invocation", Some("this")) => Some(CallForm::This(arguments)),
        ("method_invocation", Some("identifier")) => {
            let object = object?.byte_range();
            match variables.receiver(object.start, &source[object.clone()]) {
                Receiver::Written(written) => Some(CallForm::Variable(written, arguments)),
                Receiver::Unwritten => None,
                Receiver::Unknown => Some(CallForm::Type(object, arguments)),
            }
        }
        ("explicit_constructor_invocation", _)
            if node.child_by_field_name("constructor")?.kind() == "this" =>
        {
            Some(CallForm::ThisConstructor(arguments))
        }
        // `outer.new T()` starts with its outer instance, not with `new`.
        ("object_creation_expression", _) if node.child(0)?.kind() == "new" => {
            if simple(node.child_by_field_name("type")?) {
                Some(CallForm::New(arguments))
            } else {
                Some(CallForm::Unread)
            }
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
