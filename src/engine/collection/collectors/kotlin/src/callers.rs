// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written callers of one name, from the syntax of one file. Nothing is resolved.

use tree_sitter::Node;

use crate::child;

/// The written calls of one name in one file: line and function of each call, and true when the
/// parser recovered from a syntax error, so calls can be missing.
type Callers = (Vec<(i64, String)>, bool);

/// Calls, constructor invocations and infix calls of `name`, also through `import ... as` in the
/// same file.
pub fn written_callers(source: &str, name: &str) -> Result<Callers, String> {
    let tree = crate::parse(source).map_err(|why| format!("Kotlin parser: {why:?}"))?;
    let text = |node: Node<'_>| source.get(node.byte_range());
    let mut followed = vec![name];
    walk(&tree, |node| {
        if node.kind() == "import" {
            let imported = child(node, "qualified_identifier").and_then(last_name);
            if imported.and_then(text) == Some(name) {
                followed.extend(child(node, "identifier").and_then(text));
            }
        }
    });
    let mut found = Vec::new();
    // The end of each open function and its name. A lambda and a class body keep the outer one.
    let mut owners: Vec<(usize, &str)> = Vec::new();
    walk(&tree, |node| {
        while owners
            .last()
            .is_some_and(|&(end, _)| end <= node.start_byte())
        {
            owners.pop();
        }
        if node.kind() == "function_declaration" {
            if let Some(declared) = node.child_by_field_name("name").and_then(text) {
                owners.push((node.end_byte(), declared));
            }
        }
        let written = callee(node)
            .and_then(last_name)
            .filter(|&written| text(written).is_some_and(|callee| followed.contains(&callee)));
        if let Some(written) = written {
            // A chain starts its call lines earlier than the name.
            let line = written.start_position().row + 1;
            let owner = owners.last().map_or("<module>", |&(_, owner)| owner);
            found.push((i64::try_from(line).unwrap_or(i64::MAX), owner.to_owned()));
        }
    });
    Ok((found, tree.root_node().has_error()))
}

/// The written callee of a call, as `observe` reads it.
fn callee(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let mut children = node.children(&mut cursor).filter(|child| !child.is_extra());
    match node.kind() {
        // Both operands can also be identifiers.
        "infix_expression" => children.nth(1).filter(|child| child.kind() == "identifier"),
        "call_expression" | "constructor_invocation" => children.next(),
        _ => None,
    }
}

/// The last name of `name`, `a.b.name`, `a?.name`, `name<T>` or a constructor type.
/// The grammar reads `!name()` as a call of `!name`, so look through the operator.
fn last_name(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    match node.kind() {
        "identifier" => Some(node),
        "unary_expression" => node.child_by_field_name("argument").and_then(last_name),
        "navigation_expression" | "qualified_identifier" | "user_type" => node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "identifier")
            .last(),
        _ => None,
    }
}

fn walk<'tree>(tree: &'tree tree_sitter::Tree, mut visit: impl FnMut(Node<'tree>)) {
    // A cursor keeps the Rust stack independent of expression nesting.
    let mut cursor = tree.walk();
    loop {
        visit(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}
