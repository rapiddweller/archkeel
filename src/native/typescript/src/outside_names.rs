// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration names that the global-write reader uses (#1546).

use tree_sitter::Node;

pub(crate) fn opaque_target(target: Node) -> bool {
    matches!(unwrapped(target).kind(), "object_pattern" | "array_pattern")
}

pub(crate) fn write_target<'t>(node: Node<'t>, k: u16, ids: [u16; 3]) -> Option<Node<'t>> {
    if k == ids[0] || k == ids[1] {
        node.child_by_field_name("left")
    } else if k == ids[2] {
        node.child_by_field_name("argument")
    } else {
        None
    }
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiverProof {
    None,
    FreshValue,
    ReactRefBox,
}

pub(crate) struct Binding<'tree> {
    pub scope: Option<Node<'tree>>,
    pub proof: ReceiverProof,
    pub initializer: Option<Node<'tree>>,
}

pub(crate) fn binding<'tree>(entries: &[NodeEntry<'tree>], decl_idx: usize) -> Binding<'tree> {
    let decl = entries[decl_idx].node;
    // A function declaration or a function value is a fresh object that the binding names: a property write on
    // it cannot reach a global (a reassignment or a second declaration is refused by `shown_receiver`).
    let mut initializer = None;
    let proof = match decl.kind() {
        // A destructuring pattern (`const { o } = { o: window }`) extracts a property of unknown
        // origin even when the right-hand side is a literal; only a bare identifier is fresh.
        "variable_declarator" => {
            let bare = decl
                .child_by_field_name("name")
                .is_some_and(|name| name.kind() == "identifier");
            let init = bare
                .then(|| decl.child_by_field_name("value").map(unwrapped))
                .flatten();
            initializer = init;
            let fresh = init.is_some_and(|value| {
                matches!(
                    value.kind(),
                    "object"
                        | "array"
                        | "class"
                        | "arrow_function"
                        | "function_expression"
                        | "generator_function"
                )
            });
            if fresh {
                ReceiverProof::FreshValue
            } else {
                ReceiverProof::None
            }
        }
        "class_declaration" | "function_declaration" | "generator_function_declaration" => {
            ReceiverProof::FreshValue
        }
        _ => ReceiverProof::None,
    };
    Binding {
        scope: binding_scope(entries, decl_idx),
        proof,
        initializer,
    }
}

pub(crate) fn shown_receiver(
    bindings: &[Binding],
    node: Node,
    assigned: Option<&Vec<Node>>,
) -> bool {
    proven_receiver(bindings, node, assigned, ReceiverProof::FreshValue)
}

pub(crate) fn shown_react_ref(
    bindings: &[Binding],
    node: Node,
    assigned: Option<&Vec<Node>>,
) -> bool {
    proven_receiver(bindings, node, assigned, ReceiverProof::ReactRefBox)
}

fn proven_receiver(
    bindings: &[Binding],
    node: Node,
    assigned: Option<&Vec<Node>>,
    expected: ReceiverProof,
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
            if found || binding.proof != expected || reassigned {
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
        match at.named_child(0) {
            Some(inner) => at = inner,
            None => break,
        }
    }
    at
}

/// The named nodes of the tree in document order, using one iterative cursor.
/// WHY: per-node `node.walk()` + `named_children().collect()` creates O(N) heap Vecs/cursors.
pub(crate) fn all_nodes(root: Node) -> Vec<Node> {
    let mut found = vec![root];
    let mut cursor = root.walk();
    if !cursor.goto_first_child() {
        return found;
    }
    loop {
        let node = cursor.node();
        if node.is_named() {
            found.push(node);
            if cursor.goto_first_child() {
                continue;
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return found;
            }
        }
    }
}

/// Kind-id table for `collect_tree`, avoiding 30+ FFI string comparisons per visited node.
#[derive(Clone, Copy)]
struct TreeKinds {
    program: u16,
    with_statement: u16,
    variable_declarator: u16,
    function_declaration: u16,
    generator_function_declaration: u16,
    class_declaration: u16,
    abstract_class_declaration: u16,
    function_expression: u16,
    generator_function: u16,
    class: u16,
    arrow_function: u16,
    method_definition: u16,
    catch_clause: u16,
    import_specifier: u16,
    namespace_import: u16,
    import_clause: u16,
    enum_declaration: u16,
    internal_module: u16,
    formal_parameters: u16,
    for_in_statement: u16,
    object_pattern: u16,
    array_pattern: u16,
    pair_pattern: u16,
    assignment_pattern: u16,
    object_assignment_pattern: u16,
    rest_pattern: u16,
    required_parameter: u16,
    optional_parameter: u16,
}

impl TreeKinds {
    fn new(language: &tree_sitter::Language) -> Self {
        let named = |name: &str| language.id_for_node_kind(name, true);
        Self {
            program: named("program"),
            with_statement: named("with_statement"),
            variable_declarator: named("variable_declarator"),
            function_declaration: named("function_declaration"),
            generator_function_declaration: named("generator_function_declaration"),
            class_declaration: named("class_declaration"),
            abstract_class_declaration: named("abstract_class_declaration"),
            function_expression: named("function_expression"),
            generator_function: named("generator_function"),
            class: named("class"),
            arrow_function: named("arrow_function"),
            method_definition: named("method_definition"),
            catch_clause: named("catch_clause"),
            import_specifier: named("import_specifier"),
            namespace_import: named("namespace_import"),
            import_clause: named("import_clause"),
            enum_declaration: named("enum_declaration"),
            internal_module: named("internal_module"),
            formal_parameters: named("formal_parameters"),
            for_in_statement: named("for_in_statement"),
            object_pattern: named("object_pattern"),
            array_pattern: named("array_pattern"),
            pair_pattern: named("pair_pattern"),
            assignment_pattern: named("assignment_pattern"),
            object_assignment_pattern: named("object_assignment_pattern"),
            rest_pattern: named("rest_pattern"),
            required_parameter: named("required_parameter"),
            optional_parameter: named("optional_parameter"),
        }
    }

    fn is_exec_scope(self, id: u16) -> bool {
        id == self.program
            || id == self.function_declaration
            || id == self.function_expression
            || id == self.generator_function
            || id == self.generator_function_declaration
            || id == self.arrow_function
            || id == self.method_definition
    }

    fn is_declarer(self, id: u16) -> bool {
        id == self.variable_declarator
            || id == self.function_declaration
            || id == self.generator_function_declaration
            || id == self.class_declaration
            || id == self.abstract_class_declaration
            || id == self.function_expression
            || id == self.generator_function
            || id == self.class
            || id == self.arrow_function
            || id == self.catch_clause
            || id == self.import_specifier
            || id == self.namespace_import
            || id == self.import_clause
            || id == self.enum_declaration
            || id == self.internal_module
            || id == self.formal_parameters
            || id == self.for_in_statement
    }

    fn is_pattern(self, id: u16) -> bool {
        id == self.object_pattern
            || id == self.array_pattern
            || id == self.pair_pattern
            || id == self.assignment_pattern
            || id == self.object_assignment_pattern
            || id == self.rest_pattern
            || id == self.required_parameter
            || id == self.optional_parameter
            || id == self.formal_parameters
    }
}

/// Collect all named nodes in document order with precomputed ancestor context.
/// WHY: eliminates repeated `.parent()` climbs in `opaque_scope`, `execution_scope`,
/// `binding_scope`, and `declaration` that otherwise scale quadratically (`O(depth^2)`).
pub(crate) fn collect_tree(root: Node<'_>) -> Vec<NodeEntry<'_>> {
    let mut entries = Vec::new();
    if !root.is_named() {
        return entries;
    }
    let kinds = TreeKinds::new(&root.language());
    let mut cursor = root.walk();
    let mut stack: Vec<usize> = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            let parent = stack.last().copied();
            let entry = make_entry(&entries, node, parent, kinds);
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
    kinds: TreeKinds,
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
    let p_id = p_entry.node.kind_id();
    let exec_scope = if kinds.is_exec_scope(p_id) {
        Some(p_idx)
    } else {
        p_entry.exec_scope
    };
    let in_with = p_entry.in_with || p_id == kinds.with_statement;
    let decl_target = if kinds.is_declarer(p_id) {
        is_bound_child(p_entry.node, p_id, node, kinds).then_some(p_idx)
    } else if kinds.is_pattern(p_id) && pattern_part(p_entry.node, p_id, node, kinds) {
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

fn is_bound_child(parent: Node, p_id: u16, at: Node, kinds: TreeKinds) -> bool {
    let field = |name: &str| {
        parent
            .child_by_field_name(name)
            .is_some_and(|found| found.id() == at.id())
    };
    if p_id == kinds.variable_declarator
        || p_id == kinds.function_declaration
        || p_id == kinds.generator_function_declaration
        || p_id == kinds.class_declaration
        || p_id == kinds.abstract_class_declaration
        || p_id == kinds.function_expression
        || p_id == kinds.generator_function
        || p_id == kinds.class
        || p_id == kinds.enum_declaration
        || p_id == kinds.internal_module
    {
        field("name")
    } else if p_id == kinds.arrow_function || p_id == kinds.catch_clause {
        field("parameter")
    } else if p_id == kinds.for_in_statement {
        field("left") && parent.child_by_field_name("kind").is_some()
    } else {
        true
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
fn pattern_part(parent: Node, p_id: u16, at: Node, kinds: TreeKinds) -> bool {
    let is = |name: &str| {
        parent
            .child_by_field_name(name)
            .is_some_and(|found| found.id() == at.id())
    };
    if p_id == kinds.assignment_pattern || p_id == kinds.object_assignment_pattern {
        is("left")
    } else if p_id == kinds.required_parameter || p_id == kinds.optional_parameter {
        is("pattern")
    } else if p_id == kinds.pair_pattern {
        is("value")
    } else {
        true
    }
}

#[cfg(test)]
#[path = "outside_names_tests.rs"]
mod tests;
