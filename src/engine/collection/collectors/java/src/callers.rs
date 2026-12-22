// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written callers of one name, from the syntax of one file. Nothing is resolved.

use tree_sitter::{Node, Tree};

/// The written calls of one name in one file: line and function of each call, and true when the
/// parser recovered from a syntax error, so calls can be missing.
type Callers = (Vec<(i64, String)>, bool);

/// Method invocations and object creations of `name`. A method reference is no call.
pub fn written_callers(source: &str, name: &str) -> Result<Callers, String> {
    let tree = crate::parse(source).map_err(|why| format!("Java parser: {why:?}"))?;
    Ok((calls(&tree, source, name), tree.root_node().has_error()))
}

fn calls(tree: &Tree, source: &str, name: &str) -> Vec<(i64, String)> {
    let text = |node: Node<'_>| source.get(node.byte_range());
    let mut found = Vec::new();
    // The end of each open method and its name. A lambda and a class body keep the outer method.
    let mut owners: Vec<(usize, &str)> = Vec::new();
    crate::walk(tree, |node| {
        while owners
            .last()
            .is_some_and(|&(end, _)| end <= node.start_byte())
        {
            owners.pop();
        }
        let callee = match node.kind() {
            "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration" => {
                if let Some(declared) = node.child_by_field_name("name").and_then(text) {
                    owners.push((node.end_byte(), declared));
                }
                None
            }
            "method_invocation" => node.child_by_field_name("name"),
            "object_creation_expression" => node.child_by_field_name("type").and_then(type_name),
            _ => None,
        };
        if let Some(written) = callee.filter(|&callee| text(callee) == Some(name)) {
            // A chain starts its call lines earlier than the name.
            let line = written.start_position().row + 1;
            let owner = owners.last().map_or("<module>", |&(_, owner)| owner);
            found.push((i64::try_from(line).unwrap_or(i64::MAX), owner.to_owned()));
        }
    });
    found
}

/// The last name of a written type: `A`, `a.b.A`, `A<T>`.
fn type_name(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    match node.kind() {
        "type_identifier" => Some(node),
        "generic_type" => node.named_child(0).and_then(type_name),
        "scoped_type_identifier" => node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "type_identifier")
            .last(),
        _ => None,
    }
}
