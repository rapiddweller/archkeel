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

pub(crate) struct NodeEntry<'tree> {
    pub node: Node<'tree>,
    pub parent: Option<usize>,
    pub exec_scope: Option<usize>,
    pub decl_target: Option<usize>,
    pub in_with: bool,
}

pub(crate) struct Binding<'tree> {
    pub scope: Option<Node<'tree>>,
    pub shown: bool,
}

pub(crate) fn binding<'tree>(entries: &[NodeEntry<'tree>], decl_idx: usize) -> Binding<'tree> {
    let decl = entries[decl_idx].node;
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
        scope: binding_scope(entries, decl_idx),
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

/// Collect all named nodes in document order with precomputed ancestor context.
/// WHY: eliminates repeated `.parent()` climbs in `opaque_scope`, `execution_scope`,
/// `binding_scope`, and `declaration` that otherwise scale quadratically (`O(depth^2)`).
pub(crate) fn collect_tree(root: Node<'_>) -> Vec<NodeEntry<'_>> {
    let mut entries = Vec::new();
    if !root.is_named() {
        return entries;
    }
    let mut cursor = root.walk();
    let mut stack: Vec<usize> = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            let parent = stack.last().copied();
            let entry = make_entry(&entries, node, parent);
            let idx = entries.len();
            entries.push(entry);
            if cursor.goto_first_child() {
                stack.push(idx);
                continue;
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return entries;
            }
            stack.pop();
        }
    }
}

fn make_entry<'tree>(
    entries: &[NodeEntry<'tree>],
    node: Node<'tree>,
    parent: Option<usize>,
) -> NodeEntry<'tree> {
    let Some(p) = parent.and_then(|idx| entries.get(idx).map(|entry| (idx, entry))) else {
        return NodeEntry {
            node,
            parent: None,
            exec_scope: None,
            decl_target: None,
            in_with: false,
        };
    };
    let (p_idx, p_entry) = p;
    let p_kind = p_entry.node.kind();
    let exec_scope = if is_exec_scope(p_kind) {
        Some(p_idx)
    } else {
        p_entry.exec_scope
    };
    let in_with = p_entry.in_with || p_kind == "with_statement";
    let decl_target = if DECLARERS.contains(&p_kind) {
        is_bound_child(p_entry.node, node).then_some(p_idx)
    } else if PATTERNS.contains(&p_kind) && pattern_part(p_entry.node, node) {
        p_entry.decl_target
    } else {
        None
    };
    NodeEntry {
        node,
        parent,
        exec_scope,
        decl_target,
        in_with,
    }
}

fn is_exec_scope(kind: &str) -> bool {
    matches!(
        kind,
        "program"
            | "function_declaration"
            | "function_expression"
            | "generator_function"
            | "generator_function_declaration"
            | "arrow_function"
            | "method_definition"
    )
}

fn is_bound_child(parent: Node, at: Node) -> bool {
    let field = |name: &str| {
        parent
            .child_by_field_name(name)
            .is_some_and(|found| found.id() == at.id())
    };
    match parent.kind() {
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
        "arrow_function" | "catch_clause" => field("parameter"),
        "for_in_statement" => field("left") && parent.child_by_field_name("kind").is_some(),
        _ => true,
    }
}

pub(crate) fn opaque_scope(entry: &NodeEntry<'_>, eval_scopes: &[Node<'_>]) -> bool {
    entry.in_with
        || eval_scopes.iter().any(|scope| {
            scope.start_byte() <= entry.node.start_byte()
                && entry.node.end_byte() <= scope.end_byte()
        })
}

pub(crate) fn binding_scope<'tree>(
    entries: &[NodeEntry<'tree>],
    decl_idx: usize,
) -> Option<Node<'tree>> {
    let entry = entries.get(decl_idx)?;
    let decl = entry.node;
    match decl.kind() {
        "variable_declarator" => variable_binding_scope(entries, entry),
        "formal_parameters" => entry
            .parent
            .and_then(|idx| entries.get(idx))
            .map(|e| e.node)
            .filter(|parent| {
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
            let parent = entry.parent.and_then(|idx| entries.get(idx))?;
            let scope = if parent.node.kind() == "export_statement" {
                parent.parent.and_then(|idx| entries.get(idx))?.node
            } else {
                parent.node
            };
            (scope.kind() == "program"
                || (decl.kind() == "class_declaration" && scope.kind() == "statement_block"))
                .then_some(scope)
        }
        "function_expression" | "generator_function" | "class" | "arrow_function" => Some(decl),
        "catch_clause" => decl.child_by_field_name("body"),
        _ => None,
    }
}

fn variable_binding_scope<'tree>(
    entries: &[NodeEntry<'tree>],
    entry: &NodeEntry<'tree>,
) -> Option<Node<'tree>> {
    let statement = entry.parent.and_then(|idx| entries.get(idx))?;
    match statement.node.kind() {
        "lexical_declaration" => statement
            .parent
            .and_then(|idx| entries.get(idx))
            .map(|e| e.node)
            .filter(|parent| {
                matches!(
                    parent.kind(),
                    "program" | "statement_block" | "for_statement" | "for_in_statement"
                )
            }),
        "variable_declaration" => {
            let scope = entry.exec_scope.and_then(|idx| entries.get(idx))?.node;
            if scope.kind() == "program" {
                Some(scope)
            } else {
                scope.child_by_field_name("body")
            }
        }
        _ => None,
    }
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
