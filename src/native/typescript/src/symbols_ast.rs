// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Syntactic declaration extraction for one TypeScript or TSX source file.
//!
//! Reads top-level and namespace-nested declarations, functions, arrow/function variables,
//! type aliases, constants, bindings, local exports, and default exports.

use tree_sitter::Node;

use crate::source::Source;
use crate::symbols_members::{push_class, push_enum, push_interface};
use crate::symbols_signature::{extract_signature, type_annotation_text};
use crate::symbols_types::{Decl, DeclKind, DefaultExport, FileDeclarations, LocalExport};
use crate::tree::nodes::{children, named_children};

/// Extract all syntactic declarations from `root`.
pub(crate) fn extract(root: Node, source: &Source) -> FileDeclarations {
    let mut out = FileDeclarations::default();
    walk_block(root, source, &[], &mut out);
    mark_overloads(&mut out.items);
    out
}

fn mark_overloads(items: &mut [Decl]) {
    let mut counts: std::collections::HashMap<(Vec<String>, String), usize> =
        std::collections::HashMap::new();
    for item in items.iter() {
        if matches!(item.kind, DeclKind::Function { .. }) {
            *counts
                .entry((item.scope.clone(), item.name.clone()))
                .or_default() += 1;
        }
    }
    for item in items.iter_mut() {
        let key = (item.scope.clone(), item.name.clone());
        let multiple = counts.get(&key).copied().unwrap_or(0) > 1;
        if let DeclKind::Function { overload_sig, .. } = &mut item.kind {
            if !multiple {
                *overload_sig = false;
            }
        }
    }
}

fn walk_block(container: Node, source: &Source, scope: &[String], out: &mut FileDeclarations) {
    for stmt in named_children(container) {
        if stmt.kind() == "export_statement" {
            if stmt.child_by_field_name("source").is_none() {
                extract_export(stmt, source, scope, out);
            }
            continue;
        }
        extract_stmt(stmt, source, scope, false, false, out);
    }
}

fn extract_export(stmt: Node, source: &Source, scope: &[String], out: &mut FileDeclarations) {
    let parts = children(stmt);
    if parts.iter().any(|p| p.kind() == "=") {
        return;
    }
    let has_default = parts.iter().any(|p| p.kind() == "default");
    if let Some(clause) = parts.iter().find(|p| p.kind() == "export_clause") {
        for spec in named_children(*clause) {
            if spec.kind() != "export_specifier" {
                continue;
            }
            let Some(local_node) = spec.child_by_field_name("name") else {
                continue;
            };
            let exported_node = spec.child_by_field_name("alias").unwrap_or(local_node);
            out.local_exports.push(LocalExport {
                local: source.text(local_node),
                exported: source.text(exported_node),
                aliased: spec.child_by_field_name("alias").is_some(),
                span: source.span(spec, None),
            });
        }
        return;
    }
    let has_decorators = parts.iter().any(|p| p.kind() == "decorator");
    for part in parts {
        if !part.is_named() || part.kind() == "decorator" {
            continue;
        }
        if has_default {
            extract_default_body(stmt, part, source, scope, has_decorators, out);
            return;
        }
        extract_stmt(part, source, scope, true, has_decorators, out);
    }
}

fn extract_default_body(
    stmt: Node,
    node: Node,
    source: &Source,
    scope: &[String],
    outer_decorators: bool,
    out: &mut FileDeclarations,
) {
    match node.kind() {
        "function_declaration"
        | "generator_function_declaration"
        | "function_expression"
        | "generator_function"
        | "arrow_function" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = source.text(name_node);
                let span = source.span(node, None);
                push_function(
                    node,
                    source,
                    scope,
                    name.clone(),
                    (false, false, false),
                    out,
                );
                if scope.is_empty() {
                    out.default_export = Some(DefaultExport::Alias { target: name, span });
                }
            } else {
                push_function(
                    node,
                    source,
                    scope,
                    "default".to_owned(),
                    (true, true, false),
                    out,
                );
            }
        }
        "class_declaration" | "abstract_class_declaration" | "class" => {
            let has_decorators = outer_decorators || has_decorator_child(node);
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = source.text(name_node);
                let span = source.span(node, None);
                push_class(
                    node,
                    source,
                    scope,
                    name.clone(),
                    false,
                    has_decorators,
                    out,
                );
                if scope.is_empty() {
                    out.default_export = Some(DefaultExport::Alias { target: name, span });
                }
            } else {
                push_class(
                    node,
                    source,
                    scope,
                    "default".to_owned(),
                    true,
                    has_decorators,
                    out,
                );
            }
        }
        "identifier" if scope.is_empty() => {
            out.default_export = Some(DefaultExport::Alias {
                target: source.text(node),
                span: source.span(stmt, None),
            });
        }
        _ if scope.is_empty() => {
            out.default_export = Some(DefaultExport::Value {
                span: source.span(stmt, None),
            });
        }
        _ => {}
    }
}

fn extract_stmt(
    node: Node,
    source: &Source,
    scope: &[String],
    exported: bool,
    outer_decorators: bool,
    out: &mut FileDeclarations,
) {
    match node.kind() {
        "ambient_declaration" => {
            for inner in named_children(node) {
                extract_stmt(inner, source, scope, exported, outer_decorators, out);
            }
        }
        "function_declaration" | "generator_function_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                push_function(
                    node,
                    source,
                    scope,
                    source.text(name),
                    (exported, false, false),
                    out,
                );
            }
        }
        "function_signature" => {
            if let Some(name) = node.child_by_field_name("name") {
                push_function(
                    node,
                    source,
                    scope,
                    source.text(name),
                    (exported, false, true),
                    out,
                );
            }
        }
        "class_declaration" | "abstract_class_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                let has_decorators = outer_decorators || has_decorator_child(node);
                push_class(
                    node,
                    source,
                    scope,
                    source.text(name),
                    exported,
                    has_decorators,
                    out,
                );
            }
        }
        "interface_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                push_interface(node, source, scope, source.text(name), exported, out);
            }
        }
        "type_alias_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                let alias = node
                    .child_by_field_name("value")
                    .map(|val| source.text(val).trim().to_owned());
                out.items.push(Decl {
                    name: source.text(name),
                    scope: scope.to_vec(),
                    exported,
                    default_named: false,
                    span: source.span(node, None),
                    kind: DeclKind::TypeAlias { alias },
                });
            }
        }
        "enum_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                push_enum(node, source, scope, source.text(name), exported, out);
            }
        }
        "lexical_declaration" | "variable_declaration" => {
            extract_variables(node, source, scope, exported, out);
        }
        "internal_module" | "module" => {
            extract_namespace(node, source, scope, exported, out);
        }
        _ => {}
    }
}

fn has_decorator_child(node: Node) -> bool {
    children(node)
        .iter()
        .any(|child| child.kind() == "decorator")
}

fn push_function(
    node: Node,
    source: &Source,
    scope: &[String],
    name: String,
    (exported, default_named, overload_sig): (bool, bool, bool),
    out: &mut FileDeclarations,
) {
    let is_async = children(node).iter().any(|c| c.kind() == "async");
    let signature = extract_signature(node, source);
    out.items.push(Decl {
        name,
        scope: scope.to_vec(),
        exported,
        default_named,
        span: source.span(node, None),
        kind: DeclKind::Function {
            is_async,
            overload_sig,
            annotation: None,
            signature: Some(signature),
        },
    });
}

fn extract_variables(
    node: Node,
    source: &Source,
    scope: &[String],
    exported: bool,
    out: &mut FileDeclarations,
) {
    let is_const = children(node).iter().any(|c| c.kind() == "const");
    for declarator in named_children(node) {
        if declarator.kind() == "variable_declarator" {
            push_variable_declarator(declarator, is_const, source, scope, exported, out);
        }
    }
}

fn push_variable_declarator(
    declarator: Node,
    is_const: bool,
    source: &Source,
    scope: &[String],
    exported: bool,
    out: &mut FileDeclarations,
) {
    let Some(name_node) = declarator.child_by_field_name("name") else {
        return;
    };
    let annotation = declarator
        .child_by_field_name("type")
        .and_then(|ty| type_annotation_text(ty, source));
    let value = declarator.child_by_field_name("value").map(unwrap_parens);
    if name_node.kind() != "identifier" {
        let mut names = Vec::new();
        collect_pattern_names(name_node, source, &mut names);
        for name in names {
            let kind = binding_kind(is_const, None);
            out.items.push(Decl {
                name,
                scope: scope.to_vec(),
                exported,
                default_named: false,
                span: source.span(declarator, None),
                kind,
            });
        }
        return;
    }
    let name = source.text(name_node);
    if let Some(val) = value {
        if push_value_decl(
            val,
            declarator,
            &name,
            annotation.clone(),
            source,
            scope,
            exported,
            out,
        ) {
            return;
        }
    }
    out.items.push(Decl {
        name,
        scope: scope.to_vec(),
        exported,
        default_named: false,
        span: source.span(declarator, None),
        kind: binding_kind(is_const, annotation),
    });
}

fn binding_kind(is_const: bool, annotation: Option<String>) -> DeclKind {
    if is_const {
        DeclKind::Constant { annotation }
    } else {
        DeclKind::Binding { annotation }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_value_decl(
    val: Node,
    declarator: Node,
    name: &str,
    annotation: Option<String>,
    source: &Source,
    scope: &[String],
    exported: bool,
    out: &mut FileDeclarations,
) -> bool {
    match val.kind() {
        "arrow_function" | "function_expression" | "generator_function" => {
            let is_async = children(val).iter().any(|c| c.kind() == "async");
            let signature = extract_signature(val, source);
            out.items.push(Decl {
                name: name.to_owned(),
                scope: scope.to_vec(),
                exported,
                default_named: false,
                span: source.span(declarator, None),
                kind: DeclKind::Function {
                    is_async,
                    overload_sig: false,
                    annotation,
                    signature: Some(signature),
                },
            });
            true
        }
        "class" => {
            let has_decorators = has_decorator_child(val);
            push_class(
                val,
                source,
                scope,
                name.to_owned(),
                exported,
                has_decorators,
                out,
            );
            true
        }
        _ => false,
    }
}

fn unwrap_parens(mut node: Node) -> Node {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = named_children(node).into_iter().next() else {
            break;
        };
        node = inner;
    }
    node
}

fn collect_pattern_names(node: Node, source: &Source, out: &mut Vec<String>) {
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => out.push(source.text(node)),
        _ => {
            for child in named_children(node) {
                if node.kind() == "pair_pattern"
                    && child.id() == node.child_by_field_name("key").map_or(0, |k| k.id())
                {
                    continue;
                }
                collect_pattern_names(child, source, out);
            }
        }
    }
}

fn extract_namespace(
    node: Node,
    source: &Source,
    scope: &[String],
    exported: bool,
    out: &mut FileDeclarations,
) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return;
    };
    if name_node.kind() == "string" {
        out.has_module_augmentation = true;
        return;
    }
    let mut parts = Vec::new();
    collect_nested_names(name_node, source, &mut parts);
    if parts.is_empty() {
        return;
    }
    let mut current_scope = scope.to_vec();
    for (idx, part) in parts.iter().enumerate() {
        let is_outer = idx == 0;
        out.items.push(Decl {
            name: part.clone(),
            scope: current_scope.clone(),
            exported: if is_outer { exported } else { true },
            default_named: false,
            span: source.span(node, None),
            kind: DeclKind::Namespace,
        });
        current_scope.push(part.clone());
    }
    if let Some(body) = node.child_by_field_name("body") {
        walk_block(body, source, &current_scope, out);
    }
}

fn collect_nested_names(node: Node, source: &Source, out: &mut Vec<String>) {
    if node.kind() == "nested_identifier" {
        for child in named_children(node) {
            collect_nested_names(child, source, out);
        }
    } else if matches!(node.kind(), "identifier" | "property_identifier") {
        out.push(source.text(node));
    }
}
