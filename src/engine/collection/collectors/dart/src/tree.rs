// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The tree helpers of the Dart parse. The walk uses no recursion, so a deep tree cannot
//! overflow the stack (AD-369).

use std::cell::Cell;

use tree_sitter::{Node, TreeCursor};

use crate::syntax::{Concern, ConcernKind, Declaration, DeclarationBody, Method, Span};
use archkeel_facts::vocab::ClassKind;

/// The excerpt of a span holds at most 400 characters. A character uses at most 4 bytes; 4 more
/// bytes let the decoder see the whole last character.
const EXCERPT_CHARS: usize = 400;
const EXCERPT_BYTES: usize = EXCERPT_CHARS * 4 + 4;

/// The bytes of one source and the start of each line, as `_Source` holds them.
pub(crate) struct Source<'a> {
    pub(crate) data: &'a [u8],
    starts: Vec<usize>,
    /// The source is valid UTF-8: then a column can continue from an earlier one on its line.
    text: bool,
    /// The last column: its line start, its byte and its UTF-16 column.
    last: Cell<(usize, usize, usize)>,
}

impl<'a> Source<'a> {
    /// The line starts: 0 and the end of each `\r\n`, `\n`, `\r`, U+2028 and U+2029.
    pub(crate) fn new(data: &'a [u8]) -> Self {
        let mut starts = vec![0];
        let mut index = 0usize;
        while let Some(&value) = data.get(index) {
            let width = match value {
                b'\r' if data.get(index.saturating_add(1)) == Some(&b'\n') => 2,
                b'\n' | b'\r' => 1,
                0xe2 if data.get(index.saturating_add(1)) == Some(&0x80)
                    && matches!(data.get(index.saturating_add(2)), Some(0xa8 | 0xa9)) =>
                {
                    3
                }
                _ => 0,
            };
            index = index.saturating_add(width.max(1));
            if width > 0 {
                starts.push(index);
            }
        }
        Self {
            data,
            starts,
            text: std::str::from_utf8(data).is_ok(),
            last: Cell::new((0, 0, 0)),
        }
    }

    /// `len(prefix.encode("utf-16-le")) // 2` for the prefix of the line before `start`. In
    /// valid UTF-8 the column continues from the last column of the same line when `start` is
    /// not before it, so a long line with many sites is read once (AD-376).
    fn column(&self, line_start: usize, start: usize) -> usize {
        let (last_line, last_byte, last_column) = self.last.get();
        // Two decodes equal one only when they split the text at a character boundary.
        let boundary = self
            .data
            .get(last_byte)
            .is_none_or(|byte| (byte & 0xc0) != 0x80);
        let from_last = self.text && boundary && last_line == line_start && last_byte <= start;
        let (from, base) = if from_last {
            (last_byte, last_column)
        } else {
            (line_start, 0)
        };
        let part = self.decode(from, start);
        let column = base.saturating_add(part.chars().map(char::len_utf16).sum::<usize>());
        self.last.set((line_start, start, column));
        column
    }

    /// `bytes[start:end].decode("utf-8", "replace")`.
    pub(crate) fn decode(&self, start: usize, end: usize) -> String {
        let end = end.min(self.data.len());
        self.data
            .get(start.min(end)..end)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .unwrap_or_default()
    }

    /// `_Source.text`.
    pub(crate) fn text(&self, node: Node<'_>) -> String {
        self.decode(node.start_byte(), node.end_byte())
    }

    /// `_Source.span`.
    pub(crate) fn span(&self, node: Node<'_>) -> Span {
        self.span_bytes(node.start_byte(), node.end_byte())
    }

    /// `_span_bytes`: the lines, the UTF-16 column and the excerpt of a byte range.
    pub(crate) fn span_bytes(&self, start: usize, end: usize) -> Span {
        let line = self.line(start);
        let line_start = self
            .starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let column = self.column(line_start, start);
        let head = self.decode(start, end.min(start.saturating_add(EXCERPT_BYTES)));
        Span {
            line,
            end_line: self.line(end),
            column,
            excerpt: first_chars(&head, EXCERPT_CHARS).to_owned(),
            start_byte: start,
            end_byte: end,
        }
    }

    /// `bisect_right(starts, offset)`: the line of a byte, from 1.
    fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset)
    }
}

/// `_walk`: the node and each node below it, in document order, without recursion.
pub(crate) struct Walk<'t> {
    cursor: TreeCursor<'t>,
    /// The depth of the cursor below the first node.
    pub(crate) depth: usize,
    started: bool,
}

impl<'t> Walk<'t> {
    pub(crate) fn new(node: Node<'t>) -> Self {
        Self {
            cursor: node.walk(),
            depth: 0,
            started: false,
        }
    }
}

impl<'t> Iterator for Walk<'t> {
    type Item = Node<'t>;

    fn next(&mut self) -> Option<Node<'t>> {
        if !self.started {
            self.started = true;
            return Some(self.cursor.node());
        }
        if self.cursor.goto_first_child() {
            self.depth = self.depth.saturating_add(1);
            return Some(self.cursor.node());
        }
        while self.depth > 0 {
            if self.cursor.goto_next_sibling() {
                return Some(self.cursor.node());
            }
            self.cursor.goto_parent();
            self.depth = self.depth.saturating_sub(1);
        }
        None
    }
}

pub(crate) fn walk(node: Node<'_>) -> Walk<'_> {
    Walk::new(node)
}

/// `text[..]` truncated to at most `count` code points.
fn first_chars(text: &str, count: usize) -> &str {
    match text.char_indices().nth(count) {
        Some((end, _)) => text.get(..end).unwrap_or(text),
        None => text,
    }
}

/// `node.named_children`.
pub(crate) fn named_children(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk()).collect()
}

/// Whether `node` has a direct child (named or anonymous) with the given `kind`.
pub(crate) fn has_child_kind(node: Node<'_>, kind: &str) -> bool {
    node.children(&mut node.walk())
        .any(|child| child.kind() == kind)
}

/// Whether `node` has a direct named child with the given `kind`.
pub(crate) fn has_named_child_kind(node: Node<'_>, kind: &str) -> bool {
    node.named_children(&mut node.walk())
        .any(|child| child.kind() == kind)
}

/// `_named`: the child of the field `kind`, else the first named child of that kind.
pub(crate) fn named<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    node.child_by_field_name(kind)
        .or_else(|| first_named_of(node, &[kind]))
}

/// `_named` on an optional node.
pub(crate) fn named_in<'t>(node: Option<Node<'t>>, kind: &str) -> Option<Node<'t>> {
    node.and_then(|node| named(node, kind))
}

/// `_named_all`: the named children of one kind.
pub(crate) fn named_all<'t>(node: Option<Node<'t>>, kind: &str) -> Vec<Node<'t>> {
    node.map(|node| {
        node.named_children(&mut node.walk())
            .filter(|child| child.kind() == kind)
            .collect()
    })
    .unwrap_or_default()
}

/// The first named child of one of `kinds`.
pub(crate) fn first_named_of<'t>(node: Node<'t>, kinds: &[&str]) -> Option<Node<'t>> {
    node.named_children(&mut node.walk())
        .find(|child| kinds.contains(&child.kind()))
}

/// The first node of one of `kinds` in the walk of `node`.
pub(crate) fn first_in_walk<'t>(node: Node<'t>, kinds: &[&str]) -> Option<Node<'t>> {
    walk(node).find(|item| kinds.contains(&item.kind()))
}

/// `_first_identifier`.
pub(crate) fn first_identifier(node: Option<Node<'_>>, source: &Source<'_>) -> Option<String> {
    let found = first_in_walk(node?, &["identifier", "type_identifier"])?;
    Some(source.text(found))
}

/// `_text_children`: the identifiers below a node, joined with dots.
pub(crate) fn text_children(node: Node<'_>, source: &Source<'_>) -> String {
    walk(node)
        .filter(|item| item.kind() == "identifier")
        .map(|item| source.text(item))
        .collect::<Vec<_>>()
        .join(".")
}

pub(crate) fn declarations(
    root: Node<'_>,
    source: &Source<'_>,
    concerns: &mut Vec<Concern>,
) -> Vec<Declaration> {
    let mut result = Vec::new();
    for node in named_children(root) {
        let declaration = match node.kind() {
            "class_declaration" => class(node, source, ClassKind::Class),
            "enum_declaration" => class(node, source, ClassKind::Enum),
            "mixin_declaration" => {
                if has_child_kind(node, "on") {
                    concerns.push(Concern {
                        kind: ConcernKind::UnsupportedDeclaration,
                        message: "Mixin on-constraints are not modeled by this parser.".to_owned(),
                        span: source.span(node),
                    });
                    continue;
                }
                class(node, source, ClassKind::Mixin)
            }
            "type_alias" => function_alias(node, source),
            "function_declaration" | "external_function_declaration" => function(node, source),
            "extension_declaration" | "extension_type_declaration" => None,
            _ => continue,
        };
        if let Some(declaration) = declaration {
            result.push(declaration);
        } else {
            concerns.push(Concern {
                kind: ConcernKind::UnsupportedDeclaration,
                message: "Dart declaration is not represented by the symbol collector.".to_owned(),
                span: source.span(node),
            });
        }
    }
    result
}

fn function_alias(node: Node<'_>, source: &Source<'_>) -> Option<Declaration> {
    let aliased = first_named_of(node, &["type"]).and_then(|aliased| aliased.named_child(0));
    if node.has_error()
        || !has_child_kind(node, "=")
        || aliased.is_none_or(|aliased| aliased.kind() != "function_type")
    {
        return None;
    }
    let name = first_named_of(node, &["type_identifier"])?;
    Some(Declaration {
        name: source.text(name),
        site: source.span(name),
        body: DeclarationBody::FunctionAlias,
    })
}

/// A top-level function: the name of its `function_signature`.
fn function(node: Node<'_>, source: &Source<'_>) -> Option<Declaration> {
    let signature = node.child_by_field_name("signature")?;
    if signature.kind() != "function_signature" {
        return None;
    }
    let name = signature.child_by_field_name("name")?;
    Some(Declaration {
        name: source.text(name),
        site: source.span(name),
        body: DeclarationBody::Function,
    })
}

/// A method of a class member: a `function_signature` in a method or in a body-less declaration.
fn method(member: Node<'_>, source: &Source<'_>) -> Option<Method> {
    let holder = first_named_of(member, &["method_declaration", "declaration"])?;
    let header = match holder.kind() {
        "method_declaration" => holder.child_by_field_name("signature")?,
        _ => holder,
    };
    let signature = first_named_of(header, &["function_signature"])?;
    let name = signature.child_by_field_name("name")?;
    Some(Method {
        name: source.text(name),
        site: source.span(name),
        is_static: has_child_kind(header, "static"),
    })
}

fn class(node: Node<'_>, source: &Source<'_>, kind: ClassKind) -> Option<Declaration> {
    let name_node = node.child_by_field_name("name")?;
    let body = node.child_by_field_name("body")?;
    let name = source.text(name_node);
    let mut fields = Vec::new();
    let mut enum_members = Vec::new();
    let mut methods = Vec::new();
    for member in named_children(body) {
        if member.kind() == "enum_entry" {
            if let Some(name) = member.child_by_field_name("name") {
                enum_members.push(source.text(name));
                fields.push((source.text(name), source.span(name)));
            }
        } else if member.kind() == "member_declaration" {
            if let Some(method) = method(member, source) {
                methods.push(method);
            } else if let Some(declaration) = first_named_of(member, &["declaration"]) {
                collect_fields(declaration, source, &mut fields);
            }
        }
    }
    Some(Declaration {
        name,
        site: source.span(name_node),
        body: DeclarationBody::Class {
            kind,
            enum_members,
            fields,
            methods,
        },
    })
}

fn collect_fields(member: Node<'_>, source: &Source<'_>, fields: &mut Vec<(String, Span)>) {
    for list in named_children(member) {
        match list.kind() {
            "initialized_identifier_list" | "static_final_declaration_list" => {
                let names = named_children(list).into_iter().filter_map(|entry| {
                    named_children(entry)
                        .into_iter()
                        .find(|n| n.kind() == "identifier")
                });
                fields.extend(names.map(|name| (source.text(name), source.span(name))));
            }
            "identifier_list" => {
                for name in named_children(list)
                    .into_iter()
                    .filter(|n| n.kind() == "identifier")
                {
                    fields.push((source.text(name), source.span(name)));
                }
            }
            _ => {}
        }
    }
}
