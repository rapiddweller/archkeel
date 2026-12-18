// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `parse` of `analyzer/dart/parse.py` (slices 3a and 3b of #880): the definitions, the
//! directives, the sites, the concerns and the first error of one source.

use std::ops::Range;
use tree_sitter::{Node, Parser};

use crate::characters::is_assigned;
use crate::dartstr::unclosed_block_comment;
use crate::directives::directives;
use crate::syntax::{CallSite, Concern, ConcernKind, Declaration, Directive, Span, Syntax};
use crate::tree::{self, walk, Source};

/// The deepest node that the parse reads. Python stops the whole scan with `RecursionError`
/// near a depth of 987; native gives a syntax concern and so a gap for the file (AD-369).
pub(crate) const MAX_DEPTH: usize = 900;

const INCOMPLETE: &str = "Tree-sitter could not parse this Dart syntax completely.";

/// One Tree-sitter parser with the Dart grammar, used for each source of a run.
pub(crate) struct DartParser {
    parser: Parser,
    /// The share of the work limit that the sites of the last source used, in thousandths.
    pub(crate) work_permille: u64,
    /// Read the written call sites too (AD-2883).
    pub(crate) call_sites: bool,
}

impl DartParser {
    pub(crate) fn new() -> Result<Self, String> {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_dart::LANGUAGE.into())
            .map_err(|error| format!("cannot load the Dart grammar: {error}"))?;
        Ok(Self {
            parser,
            work_permille: 0,
            call_sites: true,
        })
    }

    /// Parse directives, supported declarations, runtime-operation sites and call sites once.
    pub(crate) fn directives(&mut self, content: &[u8]) -> Parsed {
        let source = Source::new(content);
        self.work_permille = 0;
        match self.front(content, &source) {
            Ok(front) => {
                let root = front.tree.root_node();
                let (loader, mirrors) = token_spans(root, &source);
                Parsed {
                    syntax: finish(front.directives, front.concerns),
                    loader,
                    mirrors,
                    declarations: front.declarations,
                    calls: if self.call_sites {
                        crate::call_sites::call_sites(root, &source)
                    } else {
                        Vec::new()
                    },
                }
            }
            Err(stopped) => Parsed {
                syntax: *stopped,
                loader: Vec::new(),
                mirrors: Vec::new(),
                declarations: Vec::new(),
                calls: Vec::new(),
            },
        }
    }

    /// The parse up to the directives, or the syntax of a source that is not parsed.
    fn front(&mut self, content: &[u8], source: &Source<'_>) -> Result<Front, Box<Syntax>> {
        // Tree-sitter keeps about a kilobyte for each open bracket: a source of 2.5 million `(`
        // takes 3 GB before one rule runs, so a source with too many openers is not parsed (AD-376).
        if let Some(at) = crate::nesting::openers_overflow(content) {
            let message = format!(
                "Dart source holds more than {} opening brackets; it is not parsed.",
                crate::nesting::MAX_OPENERS
            );
            let concern = syntax_concern(source, at, at.saturating_add(1), &message);
            return Err(Box::new(finish(Vec::new(), vec![concern])));
        }
        let Some(tree) = self.parser.parse(content, None) else {
            // Tree-sitter returns no tree only after a cancel or a timeout, and this parser sets
            // neither. The concern keeps the file out of the facts if that changes.
            let concern = syntax_concern(source, 0, content.len(), INCOMPLETE);
            return Err(Box::new(finish(Vec::new(), vec![concern])));
        };
        let root = tree.root_node();
        let (mut concerns, _) = tree_concerns(root, source);
        if let Some(start) = unclosed_block_comment(content) {
            let message = "Dart source ends inside a nested block comment.";
            concerns.push(syntax_concern(source, start, content.len(), message));
        }
        concerns.extend(encoding_concern(content, source));
        let directives = directives(root, source, &mut concerns);
        let declarations = tree::declarations(root, source, &mut concerns);
        Ok(Front {
            declarations,
            tree,
            concerns,
            directives,
        })
    }
}

/// What one parse of a source gives.
pub(crate) struct Parsed {
    pub(crate) syntax: Syntax,
    /// The `spawnUri` operations.
    pub(crate) loader: Vec<Operation>,
    /// The mirror operations.
    pub(crate) mirrors: Vec<Operation>,
    pub(crate) declarations: Vec<Declaration>,
    pub(crate) calls: Vec<CallSite>,
}

pub(crate) struct Operation {
    pub(crate) site: Span,
    pub(crate) expression: Range<usize>,
    pub(crate) item: String,
}

fn token_spans(root: Node<'_>, source: &Source<'_>) -> (Vec<Operation>, Vec<Operation>) {
    let mut loader = Vec::new();
    let mut mirrors = Vec::new();
    for node in walk(root) {
        if !matches!(node.kind(), "identifier" | "type_identifier") {
            continue;
        }
        let sites = match source.data.get(node.byte_range()) {
            Some(b"spawnUri") => &mut loader,
            Some(b"currentMirrorSystem" | b"reflect" | b"reflectClass" | b"reflectType") => {
                &mut mirrors
            }
            _ => continue,
        };
        let expression = expression_of(node);
        if expression.has_error() {
            continue;
        }
        sites.push(Operation {
            site: source.span(node),
            expression: expression.byte_range(),
            item: enclosing_item(node, source.data),
        });
    }
    (loader, mirrors)
}

/// The enclosing items of an operation as JSON `[[label, name], ...]`, outermost first. The
/// operation anchor hashes this text and an approval binds the anchor, so the labels are fixed
/// words that do not follow a grammar release (AD-4430).
fn enclosing_item(mut node: Node<'_>, data: &[u8]) -> String {
    let mut items = Vec::new();
    while let Some(parent) = node.parent() {
        node = parent;
        let Some(item) = containing_declaration(node) else {
            continue;
        };
        let Some(label) = item_label(item.kind()) else {
            continue;
        };
        let name = item.child_by_field_name("name").map(|name| {
            // An extension type names its type parameters with its name.
            if name.kind() == "extension_type_name" {
                name.named_child(0).unwrap_or(name)
            } else {
                name
            }
        });
        if let Some(name) = name.and_then(|name| name.utf8_text(data).ok()) {
            items.push((label, name));
        }
    }
    items.reverse();
    serde_json::to_string(&items).unwrap_or_default()
}

/// The anchor label of an item kind. A mixin and a factory constructor have no label: the
/// anchors of the first native release never named one, and a new label would void each
/// approval inside one.
fn item_label(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "class_declaration" => "class_definition",
        "extension_declaration" => "extension_declaration",
        "extension_type_declaration" => "extension_type_declaration",
        "enum_declaration" => "enum_declaration",
        "function_signature" => "function_signature",
        "getter_signature" => "getter_signature",
        "setter_signature" => "setter_signature",
        "operator_signature" => "operator_signature",
        "constructor_signature" => "constructor_signature",
        _ => return None,
    })
}

fn containing_declaration(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "function_body" => {
            let mut previous = node.prev_named_sibling()?;
            while previous.is_extra() {
                previous = previous.prev_named_sibling()?;
            }
            if previous.kind() == "method_signature" {
                previous.named_child(0)
            } else {
                Some(previous)
            }
        }
        "class_declaration"
        | "extension_declaration"
        | "extension_type_declaration"
        | "enum_declaration" => Some(node),
        _ => None,
    }
}

fn expression_of(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent() {
        // The variable list of a top-level declaration bounds its expression, as a direct child of
        // the file does: the digest of an approved site stays the same.
        if parent.parent().is_none() || parent.kind() == "top_level_variable_declaration" {
            break;
        }
        node = parent;
        if matches!(
            node.kind(),
            "expression_statement"
                | "return_statement"
                | "function_body"
                | "initialized_variable_declaration"
                | "local_variable_declaration"
        ) {
            break;
        }
    }
    node
}

/// The parse of one source up to its directives.
struct Front {
    declarations: Vec<Declaration>,
    tree: tree_sitter::Tree,
    concerns: Vec<Concern>,
    directives: Vec<Directive>,
}

fn finish(directives: Vec<Directive>, mut concerns: Vec<Concern>) -> Syntax {
    concerns.sort_by(|a, b| {
        (a.span.start_byte, a.kind.as_str()).cmp(&(b.span.start_byte, b.kind.as_str()))
    });
    let first_error = concerns
        .iter()
        .find(|item| item.kind.is_error())
        .map(|item| item.span.clone());
    Syntax {
        directives,
        complete: concerns.is_empty(),
        concerns,
        first_error,
    }
}

/// The UTF-8 error of Python, or else the first code point that Unicode 14 does not assign.
/// Python 3.12 and later read such a code point with newer Unicode data than the oracle Python
/// 3.11, so `\w` can differ: native names the file (L-27, AD-369).
fn encoding_concern(content: &[u8], source: &Source<'_>) -> Option<Concern> {
    let (start, end, message) = match std::str::from_utf8(content) {
        Err(error) => {
            let start = error.valid_up_to();
            let end = error
                .error_len()
                .map_or(content.len(), |length| start.saturating_add(length));
            (start, end, "Dart source is not valid UTF-8.")
        }
        Ok(text) => {
            let (start, c) = text.char_indices().find(|(_, c)| !is_assigned(*c))?;
            let message = "Dart source holds a code point that Unicode 14 does not assign.";
            (start, start.saturating_add(c.len_utf8()), message)
        }
    };
    Some(Concern {
        kind: ConcernKind::InvalidEncoding,
        message: message.to_owned(),
        span: source.span_bytes(start, end),
    })
}

fn syntax_concern(source: &Source<'_>, start: usize, end: usize, message: &str) -> Concern {
    Concern {
        kind: ConcernKind::SyntaxError,
        message: message.to_owned(),
        span: source.span_bytes(start, end),
    }
}

/// Each error and missing node, and the first node below `MAX_DEPTH`, in document order, and
/// whether the tree reaches `MAX_DEPTH`.
fn tree_concerns(root: Node<'_>, source: &Source<'_>) -> (Vec<Concern>, bool) {
    let mut concerns = Vec::new();
    let mut deep = false;
    let mut nodes = walk(root);
    while let Some(node) = nodes.next() {
        if node.is_error() || node.is_missing() {
            concerns.push(Concern {
                kind: ConcernKind::SyntaxError,
                message: INCOMPLETE.to_owned(),
                span: source.span(node),
            });
        }
        if !deep && nodes.depth >= MAX_DEPTH {
            deep = true;
            let message = format!("Dart source nests deeper than {MAX_DEPTH} levels.");
            concerns.push(syntax_concern(
                source,
                node.start_byte(),
                node.end_byte(),
                &message,
            ));
        }
    }
    (concerns, deep)
}

#[cfg(test)]
#[path = "../tests/unit/parse_tests.rs"]
mod tests;
