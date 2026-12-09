// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration names that the global-write reader uses (#1546).

use tree_sitter::Node;

pub(crate) fn target_root(target: Node) -> Node {
    let mut root = unwrapped(target);
    while let Some(object) = matches!(root.kind(), "member_expression" | "subscript_expression")
        .then(|| root.child_by_field_name("object"))
        .flatten()
    {
        root = unwrapped(object);
    }
    root
}

pub(crate) struct Binding<'tree> {
    pub scope: Option<Node<'tree>>,
    pub shown: bool,
}

pub(crate) fn binding(decl: Node) -> Binding {
    // A function declaration or a function value is a fresh object that the binding names: a property write on
    // it cannot reach a global (a reassignment or a second declaration is refused by `shown_receiver`).
    let shown = match decl.kind() {
        // A destructuring pattern (`const { o } = { o: window }`) extracts a property of unknown
        // origin even when the right-hand side is a literal; only a bare identifier is fresh.
        "variable_declarator" => {
            decl.child_by_field_name("name")
                .is_some_and(|name| name.kind() == "identifier")
                && decl
                    .child_by_field_name("value")
                    .map(unwrapped)
                    .is_some_and(|value| {
                        matches!(
                            value.kind(),
                            "object"
                                | "array"
                                | "class"
                                | "arrow_function"
                                | "function_expression"
                                | "generator_function"
                        )
                    })
        }
        "class_declaration" | "function_declaration" | "generator_function_declaration" => true,
        _ => false,
    };
    Binding {
        scope: binding_scope(decl),
        shown,
    }
}

pub(crate) fn shown_receiver(
    bindings: &[Binding],
    node: Node,
    assigned: Option<&Vec<Node>>,
) -> bool {
    let mut found = false;
    for binding in bindings {
        let Some(scope) = binding.scope else {
            return false;
        };
        if scope.start_byte() <= node.start_byte() && node.end_byte() <= scope.end_byte() {
            let reassigned = assigned.into_iter().flatten().any(|assignment| {
                scope.start_byte() <= assignment.start_byte()
                    && assignment.end_byte() <= scope.end_byte()
            });
            if found || !binding.shown || reassigned {
                return false;
            }
            found = true;
        }
    }
    found
}

pub(crate) fn named_children(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

pub(crate) fn unwrapped(node: Node) -> Node {
    let mut at = node;
    while matches!(
        at.kind(),
        "parenthesized_expression"
            | "as_expression"
            | "non_null_expression"
            | "satisfies_expression"
            | "type_assertion"
    ) {
        match named_children(at).first() {
            Some(inner) => at = *inner,
            None => break,
        }
    }
    at
}

/// The nodes of the tree in document order, without a recursion.
pub(crate) fn all_nodes(root: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        found.push(node);
        let mut cursor = node.walk();
        let mut children: Vec<_> = node.named_children(&mut cursor).collect();
        children.reverse();
        pending.extend(children);
    }
    found
}

/// The kinds that pass a declared name up to its declaration.
const PATTERNS: [&str; 9] = [
    "object_pattern",
    "array_pattern",
    "pair_pattern",
    "assignment_pattern",
    "object_assignment_pattern",
    "rest_pattern",
    "required_parameter",
    "optional_parameter",
    "formal_parameters",
];

/// The kinds that declare the name below them.
const DECLARERS: [&str; 17] = [
    "variable_declarator",
    "function_declaration",
    "generator_function_declaration",
    "class_declaration",
    "abstract_class_declaration",
    "function_expression",
    "generator_function",
    "class",
    "arrow_function",
    "catch_clause",
    "import_specifier",
    "namespace_import",
    "import_clause",
    "enum_declaration",
    "internal_module",
    "formal_parameters",
    "for_in_statement",
];

pub(crate) fn opaque_scope(node: Node, eval_scopes: &[Node]) -> bool {
    if eval_scopes
        .iter()
        .any(|scope| scope.start_byte() <= node.start_byte() && node.end_byte() <= scope.end_byte())
    {
        return true;
    }
    let mut parent = node.parent();
    while let Some(at) = parent {
        if at.kind() == "with_statement" {
            return true;
        }
        parent = at.parent();
    }
    false
}

pub(crate) fn execution_scope(node: Node) -> Option<Node> {
    let mut at = node.parent();
    while let Some(node) = at {
        if matches!(
            node.kind(),
            "program"
                | "function_declaration"
                | "function_expression"
                | "generator_function"
                | "generator_function_declaration"
                | "arrow_function"
                | "method_definition"
        ) {
            return Some(node);
        }
        at = node.parent();
    }
    None
}

pub(crate) fn binding_scope(decl: Node) -> Option<Node> {
    match decl.kind() {
        "variable_declarator" => {
            let statement = decl.parent()?;
            match statement.kind() {
                "lexical_declaration" => statement.parent().filter(|parent| {
                    matches!(
                        parent.kind(),
                        "program" | "statement_block" | "for_statement" | "for_in_statement"
                    )
                }),
                "variable_declaration" => {
                    let scope = execution_scope(decl)?;
                    if scope.kind() == "program" {
                        Some(scope)
                    } else {
                        scope.child_by_field_name("body")
                    }
                }
                _ => None,
            }
        }
        "formal_parameters" => decl.parent().filter(|parent| {
            matches!(
                parent.kind(),
                "function_declaration"
                    | "function_expression"
                    | "generator_function"
                    | "generator_function_declaration"
                    | "arrow_function"
                    | "method_definition"
            )
        }),
        "function_declaration" | "generator_function_declaration" | "class_declaration" => {
            let parent = decl.parent()?;
            let scope = if parent.kind() == "export_statement" {
                parent.parent()?
            } else {
                parent
            };
            (scope.kind() == "program"
                || (decl.kind() == "class_declaration" && scope.kind() == "statement_block"))
                .then_some(scope)
        }
        "function_expression" | "generator_function" | "class" => Some(decl),
        "arrow_function" => Some(decl),
        "catch_clause" => decl.child_by_field_name("body"),
        _ => None,
    }
}

/// The declaration that binds the identifier, when the pattern is known.
pub(crate) fn declaration(node: Node) -> Option<Node> {
    let mut at = node;
    while let Some(parent) = at.parent() {
        let kind = Node::kind(&parent);
        if DECLARERS.contains(&kind) {
            let field = |name: &str| {
                parent
                    .child_by_field_name(name)
                    .is_some_and(|found| found.id() == at.id())
            };
            let bound = match kind {
                "variable_declarator"
                | "function_declaration"
                | "generator_function_declaration"
                | "class_declaration"
                | "abstract_class_declaration"
                | "function_expression"
                | "generator_function"
                | "class"
                | "enum_declaration"
                | "internal_module" => field("name"),
                "arrow_function" => field("parameter"),
                "catch_clause" => field("parameter"),
                "for_in_statement" => field("left") && parent.child_by_field_name("kind").is_some(),
                _ => true,
            };
            return bound.then_some(parent);
        }
        if !PATTERNS.contains(&kind) || !pattern_part(parent, at) {
            return None;
        }
        at = parent;
    }
    None
}

/// `at` is the bound part of the pattern `parent`, not a default value or a key.
fn pattern_part(parent: Node, at: Node) -> bool {
    let is = |name: &str| {
        parent
            .child_by_field_name(name)
            .is_some_and(|found| found.id() == at.id())
    };
    match Node::kind(&parent) {
        "assignment_pattern" | "object_assignment_pattern" => is("left"),
        "required_parameter" | "optional_parameter" => is("pattern"),
        "pair_pattern" => is("value"),
        _ => true,
    }
}

#[cfg(test)]
#[path = "outside_names_tests.rs"]
mod tests;
