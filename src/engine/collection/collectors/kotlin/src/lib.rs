// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Kotlin syntax observations for one source file. Byte ranges refer to the supplied UTF-8 text.
//! This is a partial inventory. It covers the named declarations listed below, explicit calls,
//! package and import paths and annotations. It does not enumerate every type reference,
//! implicit operator call, lambda, parameter or generated member. An empty result never proves
//! the absence of dependencies. Gaps record visible parse or extraction failures only.
//! Names are written spellings. Neither an import nor a call establishes a resolved target.

use archkeel_facts::envelope::{CollectorFailure, Reply};
use archkeel_facts::request::KotlinRequest;
use archkeel_facts::vocab::ClassKind;
use archkeel_syntax_inventory::Declaration as Item;
use std::ops::Range;
use tree_sitter::{Node, Parser};

/// Collect file-backed Kotlin declarations from the supplied source inventory.
pub fn typed_reply(
    request: KotlinRequest,
    candidates: Vec<String>,
    excluded: &[String],
) -> Result<Reply, CollectorFailure> {
    archkeel_syntax_inventory::collect(request, candidates, excluded, declarations)
}

/// A written declaration with a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declaration {
    /// Class, including enum and annotation classes.
    Class,
    /// Interface, including functional interfaces.
    Interface,
    /// Named singleton.
    Object,
    /// Function, including nested functions.
    Function,
    /// Alias for a type.
    TypeAlias,
    /// A single binding in a val or var declaration.
    Property,
    /// Named entry in an enum class, with or without a body.
    EnumEntry,
}

/// Syntax found in a file, in source traversal order.
#[derive(Debug, PartialEq, Eq)]
pub enum Syntax {
    /// Package path.
    Package(Range<usize>),
    /// Written annotation type without an argument list. Its name occupies the site span.
    Annotation,
    /// An import with its written path and optional alias.
    Import {
        /// Qualified identifier without a wildcard.
        path: Range<usize>,
        /// The identifier after the as keyword.
        alias: Option<Range<usize>>,
        /// The import ends in a wildcard.
        wildcard: bool,
    },
    /// Kind and written identifier.
    Definition(Declaration, Range<usize>),
    /// The callee expression. The site also includes the arguments.
    Call(Range<usize>),
    /// Parser recovery, missing token or incomplete observation.
    Gap,
}

/// A lexical site in the source. Gaps restrict coverage even when other sites survive.
#[derive(Debug, PartialEq, Eq)]
pub struct Site {
    /// Full span of the syntax.
    pub span: Range<usize>,
    /// Index of the closest recorded enclosing declaration, if present.
    pub enclosing: Option<usize>,
    /// The observation.
    pub syntax: Syntax,
}

/// Failures that prevent a file inventory.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The parser cannot load the linked grammar.
    Grammar,
    /// Tree-sitter uses 32-bit byte offsets.
    InputTooLarge,
    /// The parser returned no syntax tree.
    NoTree,
}

/// Collect syntax from source text already read by the caller.
pub fn collect(source: &str) -> Result<Vec<Site>, Failure> {
    if u32::try_from(source.len()).is_err() {
        return Err(Failure::InputTooLarge);
    }
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_kotlin_ng::LANGUAGE.into())
        .map_err(|_| Failure::Grammar)?;
    let tree = parser.parse(source, None).ok_or(Failure::NoTree)?;
    let mut cursor = tree.walk();
    let mut sites = Vec::new();
    let mut owners = Vec::new();
    loop {
        let node = cursor.node();
        if let Some(syntax) = observe(node) {
            let enclosing = owners.last().map(|&(_, index)| index);
            if matches!(syntax, Syntax::Definition(..)) {
                owners.push((node.id(), sites.len()));
            }
            sites.push(Site {
                span: node.byte_range(),
                enclosing,
                syntax,
            });
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if owners
                .last()
                .is_some_and(|&(id, _)| id == cursor.node().id())
            {
                owners.pop();
            }
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return Ok(sites);
            }
        }
    }
}

fn child<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .find(|child| child.kind() == kind);
    found
}

// The grammar puts a prefix operator on the first name of a callee: `!a.b()` (#3015).
fn without_prefix(callee: Node<'_>) -> Range<usize> {
    let mut start = callee.start_byte();
    let mut first = Some(callee);
    while let Some(node) = first {
        first = node.child(0);
        if node.kind() == "unary_expression" && first.is_some_and(|operator| !operator.is_named()) {
            first = node.child_by_field_name("argument");
            start = first.map_or(start, |argument| argument.start_byte());
        }
    }
    start..callee.end_byte()
}

fn observe(node: Node<'_>) -> Option<Syntax> {
    if node.is_error() || node.is_missing() {
        return Some(Syntax::Gap);
    }
    if !node.is_named() {
        return None;
    }
    let (kind, name) = match node.kind() {
        "user_type"
            if node.parent().is_some_and(|parent| {
                matches!(parent.kind(), "annotation" | "file_annotation")
            }) =>
        {
            return Some(Syntax::Annotation)
        }
        "package_header" => {
            return Some(
                child(node, "qualified_identifier")
                    .map_or(Syntax::Gap, |path| Syntax::Package(path.byte_range())),
            )
        }
        "import" => {
            return Some(
                child(node, "qualified_identifier").map_or(Syntax::Gap, |path| Syntax::Import {
                    path: path.byte_range(),
                    alias: child(node, "identifier").map(|alias| alias.byte_range()),
                    wildcard: child(node, "*").is_some(),
                }),
            )
        }
        "call_expression"
        | "constructor_invocation"
        | "constructor_delegation_call"
        | "infix_expression" => {
            let mut cursor = node.walk();
            let mut children = node.children(&mut cursor).filter(|child| !child.is_extra());
            let callee = if node.kind() == "infix_expression" {
                // Both operands can also be identifiers.
                children.nth(1).filter(|child| child.kind() == "identifier")
            } else {
                children
                    .next()
                    .filter(|child| child.kind() != "value_arguments")
            };
            return Some(
                callee
                    .filter(|child| !child.is_missing())
                    .map_or(Syntax::Gap, |expr| Syntax::Call(without_prefix(expr))),
            );
        }
        "enum_entry" => (Declaration::EnumEntry, child(node, "identifier")),
        "class_declaration" => {
            let kind = if child(node, "interface").is_some() {
                Declaration::Interface
            } else {
                Declaration::Class
            };
            (kind, node.child_by_field_name("name"))
        }
        "object_declaration" | "companion_object" => {
            (Declaration::Object, node.child_by_field_name("name"))
        }
        "function_declaration" => (Declaration::Function, node.child_by_field_name("name")),
        "type_alias" => (Declaration::TypeAlias, node.child_by_field_name("type")),
        "class_parameter" if child(node, "val").is_some() || child(node, "var").is_some() => {
            (Declaration::Property, child(node, "identifier"))
        }
        "property_declaration" => (
            Declaration::Property,
            child(node, "variable_declaration").and_then(|binding| child(binding, "identifier")),
        ),
        _ => return None,
    };
    Some(
        name.filter(|name| !name.is_missing())
            .map_or(Syntax::Gap, |name| {
                Syntax::Definition(kind, name.byte_range())
            }),
    )
}

// A call in a property belongs to the function around the property.
fn caller(sites: &[Site], mut enclosing: Option<usize>) -> Option<Range<usize>> {
    while let Some(site) = enclosing.and_then(|index| sites.get(index)) {
        match &site.syntax {
            Syntax::Definition(Declaration::Property, _) => enclosing = site.enclosing,
            Syntax::Definition(Declaration::Function, name) => return Some(name.clone()),
            _ => break,
        }
    }
    None
}

fn declarations(source: &str) -> Result<Vec<Item>, String> {
    let sites = collect(source).map_err(|error| format!("Kotlin parser: {error:?}"))?;
    let mut result = Vec::new();
    // An unnamed companion has no owner index. Its members cannot belong to the outer class.
    let mut gap_end = 0;
    for site in &sites {
        let (kind, name) = match &site.syntax {
            Syntax::Gap => {
                gap_end = gap_end.max(site.span.end);
                result.push(Item::Gap(site.span.clone()));
                continue;
            }
            Syntax::Definition(kind, name) => (*kind, name.clone()),
            Syntax::Call(callee) => {
                result.push(Item::Call {
                    callee: callee.clone(),
                    site: site.span.clone(),
                    caller: caller(&sites, site.enclosing),
                });
                continue;
            }
            Syntax::Package(_) | Syntax::Annotation | Syntax::Import { .. } => continue,
        };
        if site.span.start < gap_end {
            continue;
        }
        result.push(match (kind, site.enclosing) {
            (Declaration::Class, None) => Item::Class {
                name,
                kind: ClassKind::Class,
                owner: None,
            },
            (Declaration::Function, None) => Item::Function(name),
            (Declaration::Function, Some(index)) => match sites.get(index) {
                Some(Site {
                    enclosing: None,
                    syntax: Syntax::Definition(Declaration::Class, owner),
                    ..
                }) => Item::Method {
                    name,
                    owner: owner.clone(),
                },
                _ => Item::Gap(name),
            },
            (Declaration::Class, Some(_))
            | (
                Declaration::Interface
                | Declaration::Object
                | Declaration::TypeAlias
                | Declaration::Property
                | Declaration::EnumEntry,
                _,
            ) => Item::Gap(name),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
