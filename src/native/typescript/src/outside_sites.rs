// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Global-object references and exact runtime-site anchors for TypeScript outside forms.

use std::collections::BTreeMap;

use archkeel_facts::data::{OperationAnchor, RuntimeSite};
use tree_sitter::{Node, TreeCursor};

use crate::source::{Source, Span};

pub(super) fn script_bindings(root: Node, source: &Source<'_>) -> Vec<super::Found> {
    let mut found = Vec::new();
    for top in super::named_children(root) {
        match Node::kind(&top) {
            "lexical_declaration" | "variable_declaration" => {
                found.extend(
                    super::named_children(top)
                        .into_iter()
                        .filter(|d| Node::kind(d) == "variable_declarator")
                        .filter_map(|d| {
                            let name = d.child_by_field_name("name")?;
                            Some(super::Found::global(source.span(d, None), name))
                        }),
                );
            }
            "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "enum_declaration"
            | "internal_module" => {
                if let Some(name) = top.child_by_field_name("name") {
                    found.push(super::Found::global(source.span(top, None), name));
                }
            }
            _ => {}
        }
    }
    found
}

/// Global-object references whose effect the collector does not resolve.
pub(crate) fn global_accesses(
    root: Node,
    bytes: &[u8],
    covered: impl Fn(&Node) -> bool,
) -> Vec<Span> {
    let source = Source::new(bytes);
    global_accesses_with_source(root, &source, covered)
        .into_iter()
        .map(|access| access.span)
        .collect()
}

#[derive(Debug)]
pub(crate) struct GlobalAccess {
    pub span: Span,
    pub kind: AccessKind,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AccessKind {
    Unresolved,
    Plain,
    BrowserMember,
}

// A bare object can escape. Computed keys, loader names and qualified chains
// can conceal a module load, so they keep the full resolution gap.
fn plain_member(parent: Node, bytes: &[u8]) -> bool {
    let Some(key) = parent
        .child_by_field_name("property")
        .filter(|n| n.kind() == "property_identifier")
        .and_then(|n| bytes.get(n.byte_range()))
    else {
        return false;
    };
    !key.contains(&b'\\')
        && !matches!(
            key,
            b"require"
                | b"importScripts"
                | b"eval"
                | b"Function"
                | b"define"
                | b"import"
                | b"constructor"
        )
        && !expression_parent(parent).is_some_and(|n| match n.kind() {
            "member_expression" | "subscript_expression" => true,
            "unary_expression" => n
                .child_by_field_name("operator")
                .is_some_and(|op| &bytes[op.byte_range()] == b"delete"),
            _ => false,
        })
}

/// Global-object references using an existing `Source`, streaming with one cursor.
/// WHY: avoids materializing `all_nodes(root)` (800k+ Vec/cursor allocs on deep chains)
/// and avoids rebuilding `Source::new(bytes)` when `parse_for` already computed line starts.
pub(crate) fn global_accesses_with_source(
    root: Node,
    source: &Source,
    covered: impl Fn(&Node) -> bool,
) -> Vec<GlobalAccess> {
    let mut found = Vec::new();
    // Refuse the whole file if a binding can hide the browser global, even after a use.
    let mut unshadowed = !root.has_error();
    let mut cursor = root.walk();
    'visit: loop {
        let node = cursor.node();
        if node.is_named() {
            found.extend(global_access(node, source, &mut unshadowed).filter(|_| !covered(&node)));
            if cursor.goto_first_child() {
                continue;
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                break 'visit;
            }
        }
    }
    if !unshadowed {
        for access in &mut found {
            if access.kind == AccessKind::BrowserMember {
                access.kind = AccessKind::Plain;
            }
        }
    }
    found
}

fn global_access(node: Node, source: &Source, unshadowed: &mut bool) -> Option<GlobalAccess> {
    let identifier = match node.kind() {
        "with_statement" | "ambient_declaration" | "internal_module" => {
            *unshadowed = false;
            return None;
        }
        "identifier" => true,
        "shorthand_property_identifier_pattern" | "type_identifier" => false,
        _ => return None,
    };
    let name = &source.data[node.byte_range()];
    if name.contains(&b'\\') || name == b"eval" {
        *unshadowed = false;
    }
    if !matches!(name, b"globalThis" | b"window" | b"self" | b"global")
        || is_typeof_operand(node, source.data)
    {
        return None;
    }
    let member = node.parent().filter(|parent| {
        identifier
            && parent.kind() == "member_expression"
            && parent.child_by_field_name("object") == Some(node)
    });
    if name == b"window" && member.is_none() {
        *unshadowed = false;
    }
    if !identifier {
        return None;
    }
    let (at, kind) = match member.filter(|m| plain_member(*m, source.data)) {
        Some(parent) if name == b"window" => (parent, AccessKind::BrowserMember),
        Some(_) => (node, AccessKind::Plain),
        None => (node, AccessKind::Unresolved),
    };
    Some(GlobalAccess {
        span: source.span(at, None),
        kind,
    })
}

fn expression_parent(mut node: Node) -> Option<Node> {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "parenthesized_expression"
            | "as_expression"
            | "non_null_expression"
            | "satisfies_expression"
            | "type_assertion" => node = parent,
            _ => return Some(parent),
        }
    }
    None
}

/// `typeof window` checks existence without reading properties or running code.
fn is_typeof_operand(node: Node, bytes: &[u8]) -> bool {
    expression_parent(node)
        .filter(|parent| parent.kind() == "unary_expression")
        .and_then(|parent| parent.child_by_field_name("operator"))
        .and_then(|op| bytes.get(op.byte_range()))
        == Some(b"typeof")
}

pub(crate) fn runtime_site(
    root: Node,
    span: &Span,
    bytes: &[u8],
    path: &str,
) -> Option<RuntimeSite> {
    let expression = trimmed_expression(bytes, span)?;
    let item = enclosing_item(root, span, bytes)?;
    let anchor = OperationAnchor::of(&item, expression)?;
    RuntimeSite::exact(path, "", anchor, expression)
}

/// Resolve runtime sites for all spans in one iterative AST pass plus sweep-line.
/// WHY: tree-sitter's `Node::parent()` walks from root per step (`O(depth^2)`), and calling
/// per-span descent repeatedly across many matches is `O(spans * depth)`.
pub(crate) fn runtime_sites(
    root: Node,
    spans: &[&Span],
    bytes: &[u8],
    path: &str,
) -> BTreeMap<(usize, usize), RuntimeSite> {
    let mut result = BTreeMap::new();
    let mut ordered = valid_spans(root, spans, bytes);
    if ordered.is_empty() {
        return result;
    }
    ordered.sort_by_key(|(span, _)| (span.bytes.start, span.bytes.end));
    let items = collect_items(root, bytes);
    let mut active: Vec<&ItemSpan<'_>> = Vec::new();
    let mut item_idx = 0usize;
    for (span, expression) in ordered {
        while let Some(item) = items
            .get(item_idx)
            .filter(|item| item.start <= span.bytes.start)
        {
            pop_ended(&mut active, item.start);
            active.push(item);
            item_idx += 1;
        }
        pop_ended(&mut active, span.bytes.start);
        let count = active.partition_point(|item| item.end >= span.bytes.end);
        if let Some(site) = build_site(&active[..count], expression, path) {
            result.insert((span.bytes.start, span.bytes.end), site);
        }
    }
    result
}

fn trimmed_expression<'a>(bytes: &'a [u8], span: &Span) -> Option<&'a str> {
    let text = std::str::from_utf8(bytes.get(span.bytes.clone())?)
        .ok()?
        .trim();
    (!text.is_empty()).then_some(text)
}

fn valid_spans<'a>(root: Node, spans: &[&'a Span], bytes: &'a [u8]) -> Vec<(&'a Span, &'a str)> {
    let (root_start, root_end) = (root.start_byte(), root.end_byte());
    spans
        .iter()
        .filter_map(|span| {
            let valid_range = span.bytes.start < span.bytes.end
                && span.bytes.start >= root_start
                && span.bytes.end <= root_end;
            valid_range
                .then(|| trimmed_expression(bytes, span).map(|expr| (*span, expr)))
                .flatten()
        })
        .collect()
}

fn pop_ended(active: &mut Vec<&ItemSpan<'_>>, pos: usize) {
    while active.last().is_some_and(|top| top.end <= pos) {
        active.pop();
    }
}

fn build_site(items: &[&ItemSpan<'_>], expression: &str, path: &str) -> Option<RuntimeSite> {
    let serialized = if items.is_empty() {
        "[]".to_owned()
    } else {
        let pairs: Vec<(&str, &str)> = items.iter().map(|item| (item.kind, item.name)).collect();
        serde_json::to_string(&pairs).ok()?
    };
    let anchor = OperationAnchor::of(&serialized, expression)?;
    RuntimeSite::exact(path, "", anchor, expression)
}

#[derive(Clone, Copy)]
struct ItemKinds {
    class_declaration: u16,
    class: u16,
    function_declaration: u16,
    function_expression: u16,
    generator_function: u16,
    generator_function_declaration: u16,
    method_definition: u16,
    arrow_function: u16,
    internal_module: u16,
}

impl ItemKinds {
    fn new(language: &tree_sitter::Language) -> Self {
        let named = |name: &str| language.id_for_node_kind(name, true);
        Self {
            class_declaration: named("class_declaration"),
            class: named("class"),
            function_declaration: named("function_declaration"),
            function_expression: named("function_expression"),
            generator_function: named("generator_function"),
            generator_function_declaration: named("generator_function_declaration"),
            method_definition: named("method_definition"),
            arrow_function: named("arrow_function"),
            internal_module: named("internal_module"),
        }
    }

    fn contains(self, id: u16) -> bool {
        id == self.class_declaration
            || id == self.class
            || id == self.function_declaration
            || id == self.function_expression
            || id == self.generator_function
            || id == self.generator_function_declaration
            || id == self.method_definition
            || id == self.arrow_function
            || id == self.internal_module
    }
}

fn is_item_kind(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "class"
            | "function_declaration"
            | "function_expression"
            | "generator_function"
            | "generator_function_declaration"
            | "method_definition"
            | "arrow_function"
            | "internal_module"
    )
}

fn item_name<'a>(node: Node, parent: Option<Node>, bytes: &'a [u8]) -> &'a str {
    let name = node.child_by_field_name("name").or_else(|| {
        parent
            .filter(|node| matches!(node.kind(), "variable_declarator"))
            .and_then(|node| node.child_by_field_name("name"))
    });
    name.and_then(|node| node.utf8_text(bytes).ok())
        .unwrap_or("")
}

struct ItemSpan<'a> {
    start: usize,
    end: usize,
    kind: &'static str,
    name: &'a str,
}

fn collect_items<'t, 'a>(root: Node<'t>, bytes: &'a [u8]) -> Vec<ItemSpan<'a>> {
    let mut items = Vec::new();
    let item_kinds = ItemKinds::new(&root.language());
    let mut cursor = root.walk();
    let mut parents: Vec<Node<'t>> = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            if item_kinds.contains(node.kind_id()) {
                items.push(ItemSpan {
                    start: node.start_byte(),
                    end: node.end_byte(),
                    kind: node.kind(),
                    name: item_name(node, parents.last().copied(), bytes),
                });
            }
            if cursor.goto_first_child() {
                parents.push(node);
                continue;
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return items;
            }
            parents.pop();
        }
    }
}

fn descend_for_range(cursor: &mut TreeCursor, start: usize, end: usize) -> bool {
    if start < end {
        if cursor.goto_first_child_for_byte(start).is_some() {
            let child = cursor.node();
            if child.start_byte() <= start && end <= child.end_byte() {
                return true;
            }
            cursor.goto_parent();
        }
        return false;
    }
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.start_byte() > start {
                break;
            }
            if start <= child.end_byte() {
                return true;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        cursor.goto_parent();
    }
    false
}

/// Descend iteratively from `root` to the deepest node covering `span` without calling `.parent()`.
fn enclosing_item(root: Node, span: &Span, bytes: &[u8]) -> Option<String> {
    if span.bytes.start > span.bytes.end
        || span.bytes.start < root.start_byte()
        || span.bytes.end > root.end_byte()
    {
        return None;
    }
    let mut items = Vec::new();
    let mut cursor = root.walk();
    let mut parent = None;
    loop {
        let node = cursor.node();
        let kind = node.kind();
        if is_item_kind(kind) {
            items.push((kind, item_name(node, parent, bytes)));
        }
        if !descend_for_range(&mut cursor, span.bytes.start, span.bytes.end) {
            break;
        }
        parent = Some(node);
    }
    serde_json::to_string(&items).ok()
}

#[cfg(test)]
#[path = "outside_sites_tests.rs"]
mod tests;
