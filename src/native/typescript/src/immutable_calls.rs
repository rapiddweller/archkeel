// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Conservative discovery calls through named imports and const callable bindings.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::direct_calls::{Body, Module, Site};
use crate::import_bindings::ImportBinding;
use crate::source::Source;
use crate::symbols_types::FileDeclarations;
use crate::tree::nodes::{children, named_children};

pub(super) fn read(
    root: Node<'_>,
    source: &Source<'_>,
    registrations: &crate::test_callbacks::Registrations<'_>,
    declarations: &FileDeclarations,
    bindings: &mut [ImportBinding],
) -> Option<Module> {
    let statements = named_children(root);
    if !statements
        .iter()
        .any(|node| matches!(node.kind(), "import_statement" | "export_statement"))
    {
        return None;
    }
    let mut names = HashMap::<&str, usize>::new();
    for binding in bindings.iter() {
        *names.entry(binding.local.as_str()).or_default() += 1;
    }
    for declaration in declarations
        .items
        .iter()
        .filter(|item| item.scope.is_empty())
    {
        *names.entry(&declaration.name).or_default() += 1;
    }
    let unique: Vec<bool> = bindings
        .iter()
        .map(|binding| {
            !binding.namespace
                && !binding.type_only
                && names.get(binding.local.as_str()) == Some(&1)
        })
        .collect();
    let mut bodies = Vec::new();
    for statement in statements {
        bodies.extend(const_bodies(statement, source, &names));
        if let Some((callback, closure)) = registrations.get(&statement.start_byte()) {
            bodies.push(Body {
                name: callback.name.clone(),
                exported: false,
                test: true,
                sites: callable_sites(*closure, source).unwrap_or_default(),
            });
        }
    }
    for (binding, unique) in bindings.iter_mut().zip(unique) {
        binding.source_unique = unique;
    }
    Some(Module {
        bodies,
        immutable_only: true,
    })
}

fn const_bodies(
    statement: Node<'_>,
    source: &Source<'_>,
    names: &HashMap<&str, usize>,
) -> Vec<Body> {
    let exported = statement.kind() == "export_statement";
    let node = if exported {
        statement
            .child_by_field_name("declaration")
            .unwrap_or(statement)
    } else {
        statement
    };
    const_declarations(node)
        .into_iter()
        .filter_map(|declaration| {
            let binding = declaration.child_by_field_name("name")?;
            let closure = declaration.child_by_field_name("value")?;
            if binding.kind() != "identifier"
                || !matches!(closure.kind(), "arrow_function" | "function_expression")
            {
                return None;
            }
            let name = source.text(binding);
            if names.get(name.as_str()) != Some(&1) {
                return None;
            }
            Some(Body {
                name,
                exported,
                test: false,
                sites: callable_sites(closure, source).unwrap_or_default(),
            })
        })
        .collect()
}

fn const_declarations(statement: Node<'_>) -> Vec<Node<'_>> {
    if statement.kind() != "lexical_declaration"
        || !children(statement)
            .iter()
            .any(|child| child.kind() == "const")
    {
        return Vec::new();
    }
    named_children(statement)
        .into_iter()
        .filter(|node| node.kind() == "variable_declarator")
        .collect()
}

fn callable_sites(closure: Node<'_>, source: &Source<'_>) -> Option<Vec<Site>> {
    if closure.child_by_field_name("name").is_some() {
        return None;
    }
    let parameters = closure.child_by_field_name("parameters")?;
    if meaningful(parameters).next().is_some() {
        return None;
    }
    let body = closure.child_by_field_name("body")?;
    let mut locals = HashSet::new();
    let mut expressions = Vec::new();
    if body.kind() != "statement_block" {
        expressions.push(body);
    } else {
        for statement in meaningful(body) {
            match statement.kind() {
                "expression_statement" | "return_statement" => {
                    expressions.extend(meaningful(statement))
                }
                "lexical_declaration" => read_locals(statement, source, &mut locals)?,
                _ => return None,
            }
        }
    }
    let mut sites = Vec::new();
    for expression in expressions {
        read_expression(expression, source, &locals, &mut sites)?;
    }
    Some(sites)
}

fn read_locals(
    statement: Node<'_>,
    source: &Source<'_>,
    locals: &mut HashSet<String>,
) -> Option<()> {
    let declarations = const_declarations(statement);
    if declarations.is_empty() {
        return None;
    }
    for declaration in declarations {
        let name = declaration
            .child_by_field_name("name")
            .filter(|name| name.kind() == "identifier")?;
        if !locals.insert(source.text(name)) {
            return None;
        }
    }
    Some(())
}

fn meaningful(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    named_children(node)
        .into_iter()
        .filter(|node| node.kind() != "comment")
}

fn read_expression(
    root: Node<'_>,
    source: &Source<'_>,
    locals: &HashSet<String>,
    sites: &mut Vec<Site>,
) -> Option<()> {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "call_expression" => {
                let callee = call_callee(node, source, locals, sites)?;
                pending.push(callee);
                pending.extend(meaningful(node.child_by_field_name("arguments")?));
            }
            "member_expression" => pending.push(node.child_by_field_name("object")?),
            "parenthesized_expression" => pending.extend(meaningful(node)),
            "identifier" | "number" | "string" | "true" | "false" | "null" => {}
            _ => return None,
        }
    }
    Some(())
}

fn call_callee<'tree>(
    node: Node<'tree>,
    source: &Source<'_>,
    locals: &HashSet<String>,
    sites: &mut Vec<Site>,
) -> Option<Node<'tree>> {
    if children(node)
        .iter()
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let callee = node.child_by_field_name("function")?;
    if callee.kind() != "identifier" {
        return Some(callee);
    }
    let name = source.text(callee);
    if name == "eval" {
        return None;
    }
    if !locals.contains(&name) {
        sites.push(Site {
            name,
            span: source.span(node, None),
        });
    }
    Some(callee)
}
