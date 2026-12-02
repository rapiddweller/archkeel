// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names that a module exports in its own written `export` statements (import-level syntax,
//! AD-2390). An `export ... from` statement is read as a binding (`import_bindings.rs`); this file
//! reads the statements without a source.

use tree_sitter::Node;

use crate::source::{Source, Span};
use crate::tree::nodes::{children, named_children};

/// The exports of one file that its own statements declare.
#[derive(Default)]
pub(crate) struct LocalExports {
    pub names: Vec<String>,
    /// An export assignment whose value is not a statically named declaration.
    pub equals: bool,
    pub runtime_exports: Vec<Span>,
}

/// The declarations whose `name` field is an exported name.
const NAMED: [&str; 11] = [
    "function_declaration",
    "generator_function_declaration",
    "class_declaration",
    "abstract_class_declaration",
    "enum_declaration",
    "interface_declaration",
    "type_alias_declaration",
    "internal_module",
    "module",
    "function_signature",
    "ambient_declaration",
];

pub(crate) fn local_exports(root: Node, source: &Source) -> LocalExports {
    let mut found = LocalExports::default();
    let mut declarations = Vec::new();
    for statement in named_children(root) {
        match statement.kind() {
            "lexical_declaration" | "variable_declaration" => {
                variables(statement, source, &mut declarations);
            }
            kind if NAMED.contains(&kind) => declared(statement, source, &mut declarations),
            _ => {}
        }
    }
    for statement in named_children(root) {
        if statement.kind() != "export_statement"
            || statement.child_by_field_name("source").is_some()
        {
            continue;
        }
        let parts = children(statement);
        if parts.iter().any(|part| part.kind() == "=") {
            let value = named_children(statement).into_iter().next();
            if let Some(name) = value
                .filter(|value| value.kind() == "identifier")
                .map(|value| source.text(value))
                .filter(|name| declarations.contains(name))
            {
                found.names.push(name);
            } else {
                found.equals = true;
                found.runtime_exports.push(source.span(statement, None));
            }
        }
        if parts.iter().any(|part| part.kind() == "default") {
            found.names.push("default".to_owned());
        }
        for part in &parts {
            match part.kind() {
                "export_clause" => clause(*part, source, &mut found.names),
                kind if NAMED.contains(&kind) => declared(*part, source, &mut found.names),
                "lexical_declaration" | "variable_declaration" => {
                    variables(*part, source, &mut found.names);
                }
                _ => {}
            }
        }
    }
    found.names.sort();
    found.names.dedup();
    found
}

fn variables(node: Node, source: &Source, out: &mut Vec<String>) {
    let names = named_children(node)
        .into_iter()
        .filter_map(|declarator| declarator.child_by_field_name("name"));
    for name in names {
        pattern(name, source, out);
    }
}

fn clause(node: Node, source: &Source, out: &mut Vec<String>) {
    for specifier in named_children(node) {
        let name = specifier
            .child_by_field_name("alias")
            .or_else(|| specifier.child_by_field_name("name"));
        out.extend(name.map(|name| source.text(name)));
    }
}

fn declared(node: Node, source: &Source, out: &mut Vec<String>) {
    if node.kind() == "ambient_declaration" {
        for inner in named_children(node) {
            if NAMED.contains(&inner.kind()) && inner.kind() != "ambient_declaration" {
                declared(inner, source, out);
            }
        }
        return;
    }
    out.extend(
        node.child_by_field_name("name")
            .map(|name| source.text(name)),
    );
}

/// The names that a binding pattern introduces.
fn pattern(node: Node, source: &Source, out: &mut Vec<String>) {
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => out.push(source.text(node)),
        _ => {
            for child in named_children(node) {
                // `{ key: value }` binds the value; the key only names the property.
                if node.kind() == "pair_pattern"
                    && child.id() == node.child_by_field_name("key").map_or(0, |key| key.id())
                {
                    continue;
                }
                pattern(child, source, out);
            }
        }
    }
}
