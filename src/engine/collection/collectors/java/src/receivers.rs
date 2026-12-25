// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written type of a receiver variable `x` in `x.m()`, by the scope rules of the grammar
//! (JLS 6.3, 6.4.1): a local or a parameter, else a field of the type around the call.

use std::collections::BTreeMap;
use std::ops::Range;

use tree_sitter::Node;

/// What a simple name in `x.m()` names.
pub(crate) enum Receiver {
    /// A variable with a written class type at this range.
    Written(Range<usize>),
    /// A variable whose type the grammar does not state as a class type: `var`, an array,
    /// a primitive, an untyped lambda parameter, a pattern or a record component.
    Unwritten,
    /// No local, parameter or field of the type around the call: a type or an inherited field.
    Unknown,
}

/// A local or a parameter, from its name to the end of its scope.
struct Variable {
    name: String,
    from: usize,
    to: usize,
    written: Option<Range<usize>>,
}

/// The variables in scope at the current node of a preorder walk.
#[derive(Default)]
pub(crate) struct Variables {
    /// The ends of the nodes that bound a local scope, with their kind.
    scopes: Vec<(usize, &'static str)>,
    variables: Vec<Variable>,
    /// The fields of each type around the node, by the end of its body.
    fields: Vec<(usize, Fields)>,
}

/// Fields by name, with their written class type.
type Fields = BTreeMap<String, Option<Range<usize>>>;

impl Variables {
    /// Visit the next node of a preorder walk.
    pub(crate) fn visit(&mut self, node: Node<'_>, source: &str) {
        let at = node.start_byte();
        while self.scopes.last().is_some_and(|(end, _)| *end <= at) {
            self.scopes.pop();
        }
        while self.variables.last().is_some_and(|v| v.to <= at) {
            self.variables.pop();
        }
        while self.fields.last().is_some_and(|(end, _)| *end <= at) {
            self.fields.pop();
        }
        let kind = node.kind();
        if let Some(scope) = SCOPES.iter().find(|scope| **scope == kind) {
            self.scopes.push((node.end_byte(), scope));
        }
        let top = self.scopes.last().map_or(0, |(end, _)| *end);
        match kind {
            "local_variable_declaration" => {
                let written = written(node.child_by_field_name("type"), source);
                let mut cursor = node.walk();
                for declarator in node.children_by_field_name("declarator", &mut cursor) {
                    self.declare(declarator, written.clone(), top, source);
                }
            }
            // A record component is a field of the record, not a local.
            "formal_parameter" if self.in_callable() => {
                self.declare(
                    node,
                    written(node.child_by_field_name("type"), source),
                    top,
                    source,
                );
            }
            "enhanced_for_statement" | "resource" if node.child_by_field_name("type").is_some() => {
                let declared = self.variables.len();
                self.declare(
                    node,
                    written(node.child_by_field_name("type"), source),
                    top,
                    source,
                );
                // The variable of an enhanced for is in scope in the body only (JLS 6.3). The
                // expression keeps an untyped entry of the name, so a call there stays open.
                let body = node.child_by_field_name("body");
                if let (Some(body), Some(v)) = (body, self.variables.get_mut(declared)) {
                    let (name, from) = (v.name.clone(), v.from);
                    v.from = body.start_byte();
                    self.push(name, from, body.start_byte(), None);
                }
            }
            "catch_formal_parameter" => self.declare(node, None, top, source),
            "spread_parameter" if self.in_callable() => {
                let mut cursor = node.walk();
                let declarator = node
                    .named_children(&mut cursor)
                    .find(|child| child.kind() == "variable_declarator");
                if let Some(declarator) = declarator {
                    self.declare(declarator, None, top, source);
                }
            }
            "lambda_expression"
            | "inferred_parameters"
            | "instanceof_expression"
            | "type_pattern"
            | "record_pattern_component" => self.declare_untyped(node, top, source),
            "class_declaration"
            | "record_declaration"
            | "enum_declaration"
            | "interface_declaration"
            | "annotation_type_declaration" => {
                if let Some(body) = node.child_by_field_name("body") {
                    self.fields
                        .push((body.end_byte(), fields(node, body, source)));
                }
            }
            _ => {}
        }
    }

    /// Declare the untyped names of a lambda or a pattern.
    fn declare_untyped(&mut self, node: Node<'_>, top: usize, source: &str) {
        let text = |name: Node<'_>| source[name.byte_range()].to_owned();
        let kind = node.kind();
        match kind {
            "lambda_expression" | "inferred_parameters" => {
                let names = match kind {
                    "lambda_expression" => {
                        node.child_by_field_name("parameters").into_iter().collect()
                    }
                    _ => {
                        let mut cursor = node.walk();
                        node.named_children(&mut cursor).collect::<Vec<_>>()
                    }
                };
                for name in names.into_iter().filter(|name| name.kind() == "identifier") {
                    self.push(text(name), name.start_byte(), top, None);
                }
            }
            // A pattern variable can be in scope after its statement (JLS 6.3.2).
            "instanceof_expression" | "type_pattern" | "record_pattern_component" => {
                let to = self.callable_end().unwrap_or(top);
                let mut cursor = node.walk();
                // The left operand of `instanceof` can be an identifier too; it declares nothing.
                let names: Vec<_> = match kind {
                    "instanceof_expression" => {
                        node.child_by_field_name("name").into_iter().collect()
                    }
                    _ => node
                        .named_children(&mut cursor)
                        .filter(|c| c.kind() == "identifier")
                        .collect(),
                };
                for name in names {
                    self.push(text(name), name.start_byte(), to, None);
                }
            }
            _ => {}
        }
    }

    /// What the simple name `name` at `at` names.
    pub(crate) fn receiver(&self, at: usize, name: &str) -> Receiver {
        let local = self
            .variables
            .iter()
            .rev()
            .find(|v| v.name == name && v.from <= at && at < v.to);
        let field = || self.fields.last().and_then(|(_, fields)| fields.get(name));
        match local.map(|v| &v.written).or_else(field) {
            Some(Some(range)) => Receiver::Written(range.clone()),
            Some(None) => Receiver::Unwritten,
            None => Receiver::Unknown,
        }
    }

    fn in_callable(&self) -> bool {
        self.scopes
            .last()
            .is_some_and(|(_, kind)| CALLABLES.contains(kind))
    }

    fn callable_end(&self) -> Option<usize> {
        self.scopes
            .iter()
            .rev()
            .find(|(_, kind)| CALLABLES.contains(kind))
            .map(|(end, _)| *end)
    }

    fn declare(&mut self, node: Node<'_>, written: Option<Range<usize>>, to: usize, source: &str) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let array = node.child_by_field_name("dimensions").is_some();
        let text = source[name.byte_range()].to_owned();
        self.push(text, name.start_byte(), to, written.filter(|_| !array));
    }

    fn push(&mut self, name: String, from: usize, to: usize, written: Option<Range<usize>>) {
        self.variables.push(Variable {
            name,
            from,
            to,
            written,
        });
    }
}

/// The nodes that end the scope of a local or a parameter declared in them.
const SCOPES: [&str; 11] = [
    "block",
    "switch_block",
    "for_statement",
    "enhanced_for_statement",
    "catch_clause",
    "try_with_resources_statement",
    "method_declaration",
    "constructor_declaration",
    "compact_constructor_declaration",
    "lambda_expression",
    "class_body",
];
const CALLABLES: [&str; 4] = [
    "method_declaration",
    "constructor_declaration",
    "compact_constructor_declaration",
    "lambda_expression",
];

/// The written class type, without type arguments. `var`, an array and a primitive give `None`.
fn written(node: Option<Node<'_>>, source: &str) -> Option<Range<usize>> {
    let node = node?;
    let bare = match node.kind() {
        "generic_type" => node.named_child(0)?,
        _ => node,
    };
    match bare.kind() {
        "scoped_type_identifier" => Some(bare.byte_range()),
        "type_identifier" if &source[bare.byte_range()] != "var" => Some(bare.byte_range()),
        _ => None,
    }
}

/// The fields that the body of a type declares. A record component, an enum constant and an
/// unreadable field type give `None`.
fn fields(node: Node<'_>, body: Node<'_>, source: &str) -> Fields {
    let mut found = BTreeMap::new();
    let mut add = |name: Node<'_>, written: Option<Range<usize>>| {
        found.insert(source[name.byte_range()].to_owned(), written);
    };
    if let Some(components) = node.child_by_field_name("parameters") {
        let mut cursor = components.walk();
        for component in components.named_children(&mut cursor) {
            let mut inner = component.walk();
            let declarator = component
                .named_children(&mut inner)
                .find(|child| child.kind() == "variable_declarator");
            if let Some(name) = component
                .child_by_field_name("name")
                .or_else(|| declarator?.child_by_field_name("name"))
            {
                add(name, None);
            }
        }
    }
    let mut cursor = body.walk();
    let mut members: Vec<Node<'_>> = body.named_children(&mut cursor).collect();
    if let Some(at) = members
        .iter()
        .position(|m| m.kind() == "enum_body_declarations")
    {
        let declarations = members.remove(at);
        let mut inner = declarations.walk();
        members.extend(declarations.named_children(&mut inner));
    }
    for member in members {
        match member.kind() {
            "enum_constant" => {
                if let Some(name) = member.child_by_field_name("name") {
                    add(name, None);
                }
            }
            "field_declaration" | "constant_declaration" => {
                let written = written(member.child_by_field_name("type"), source);
                let mut inner = member.walk();
                let declarators: Vec<_> = member
                    .children_by_field_name("declarator", &mut inner)
                    .collect();
                for (name, array) in declarators.into_iter().filter_map(|declarator| {
                    let array = declarator.child_by_field_name("dimensions").is_some();
                    Some((declarator.child_by_field_name("name")?, array))
                }) {
                    add(name, written.clone().filter(|_| !array));
                }
            }
            _ => {}
        }
    }
    found
}
