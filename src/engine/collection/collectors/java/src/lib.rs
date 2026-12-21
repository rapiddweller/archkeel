// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Locate Java syntax in one checked source without resolving names or launching a JVM.

use std::ops::Range;

use archkeel_facts::envelope::{CollectorFailure, Reply};
use archkeel_facts::request::JavaRequest;
use archkeel_syntax_inventory::Declaration as Item;
use tree_sitter::{Node, Parser, Tree};

/// Collect file-backed Java declarations from the supplied source inventory.
pub fn typed_reply(
    request: JavaRequest,
    candidates: Vec<String>,
    excluded: &[String],
) -> Result<Reply, CollectorFailure> {
    archkeel_syntax_inventory::collect(request, candidates, excluded, declarations)
}

/// Syntax visible at a source location.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// A named Java module.
    Module,
    /// The package of the compilation unit.
    Package,
    /// A written import. The name excludes the optional wildcard.
    Import {
        /// Imports static members.
        is_static: bool,
        /// Imports all accessible names.
        wildcard: bool,
    },
    /// A named class.
    Class,
    /// An interface.
    Interface,
    /// A record.
    Record,
    /// An enumeration.
    Enum,
    /// An annotation type.
    Annotation,
    /// A method declaration.
    Method,
    /// An ordinary or compact constructor declaration.
    Constructor,
    /// A method invocation, without a binding claim.
    Call,
    /// An explicit constructor delegation or object creation.
    ConstructorCall,
}

/// Half-open UTF-8 byte ranges in the original input. Nested sites can overlap.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Site {
    /// The grammar construct at this site.
    pub kind: Kind,
    /// The written name or type, including any type arguments.
    pub name: Range<usize>,
    /// The full source extent of this construct.
    pub extent: Range<usize>,
}

/// Observations in tree order. A clean parse does not imply resolution coverage.
#[derive(Debug, Eq, PartialEq)]
pub struct Syntax {
    /// True if the parser recovered from malformed syntax.
    pub has_errors: bool,
    /// Observations with a present, intact name.
    pub sites: Vec<Site>,
}

/// The parser could not produce a syntax tree.
#[derive(Debug, Eq, PartialEq)]
pub enum Failure {
    /// The linked grammar is incompatible with the parser.
    Grammar,
    /// The parser stopped before it could return a tree.
    Stopped,
    /// Tree-sitter represents source offsets in 32 bits.
    SourceTooLarge,
}

/// Parse one UTF-8 source. Keep intact observations even if another region is invalid.
pub fn collect(source: &str) -> Result<Syntax, Failure> {
    Ok(observations(&parse(source)?))
}

fn parse(source: &str) -> Result<Tree, Failure> {
    u32::try_from(source.len()).map_err(|_| Failure::SourceTooLarge)?;
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .map_err(|_| Failure::Grammar)?;
    parser.parse(source, None).ok_or(Failure::Stopped)
}

fn observations(tree: &Tree) -> Syntax {
    let mut syntax = Syntax {
        has_errors: tree.root_node().has_error(),
        sites: Vec::new(),
    };
    // A cursor keeps the Rust stack independent of expression nesting.
    let mut cursor = tree.walk();
    loop {
        if let Some(site) = observe(cursor.node()) {
            syntax.sites.push(site);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return syntax;
            }
        }
    }
}

fn observe(node: Node<'_>) -> Option<Site> {
    let (kind, name) = match node.kind() {
        "package_declaration" if !node.has_error() => (Kind::Package, qualified_name(node)?),
        "import_declaration" => {
            if node.has_error() {
                return None;
            }
            let mut cursor = node.walk();
            let mut is_static = false;
            let mut wildcard = false;
            for child in node.children(&mut cursor) {
                is_static |= child.kind() == "static";
                wildcard |= child.kind() == "asterisk";
            }
            (
                Kind::Import {
                    is_static,
                    wildcard,
                },
                qualified_name(node)?,
            )
        }
        "object_creation_expression" => (Kind::ConstructorCall, node.child_by_field_name("type")?),
        "explicit_constructor_invocation" => (
            Kind::ConstructorCall,
            node.child_by_field_name("constructor")?,
        ),
        _ => (named_kind(node.kind())?, node.child_by_field_name("name")?),
    };
    if name.has_error() || name.is_missing() || name.byte_range().is_empty() {
        return None;
    }
    Some(Site {
        kind,
        name: name.byte_range(),
        extent: node.byte_range(),
    })
}

fn qualified_name(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let name = node
        .named_children(&mut cursor)
        .find(|child| matches!(child.kind(), "identifier" | "scoped_identifier"));
    name
}

// A package can contain comments and spaces between identifiers.
fn package_name(tree: &Tree, span: Range<usize>, source: &str) -> Option<String> {
    let mut node = tree
        .root_node()
        .named_descendant_for_byte_range(span.start, span.end)?;
    let mut parts = Vec::new();
    while let Some(scope) = node.child_by_field_name("scope") {
        parts.push(&source[node.child_by_field_name("name")?.byte_range()]);
        node = scope;
    }
    parts.push(&source[node.byte_range()]);
    parts.reverse();
    Some(parts.join("."))
}

fn named_kind(kind: &str) -> Option<Kind> {
    Some(match kind {
        "module_declaration" => Kind::Module,
        "class_declaration" => Kind::Class,
        "interface_declaration" => Kind::Interface,
        "record_declaration" => Kind::Record,
        "enum_declaration" => Kind::Enum,
        "annotation_type_declaration" => Kind::Annotation,
        "method_declaration" => Kind::Method,
        "constructor_declaration" | "compact_constructor_declaration" => Kind::Constructor,
        "method_invocation" => Kind::Call,
        _ => return None,
    })
}

fn declarations(source: &str) -> Result<Vec<Item>, String> {
    let tree = parse(source).map_err(|error| format!("Java parser: {error:?}"))?;
    let syntax = observations(&tree);
    let mut result = Vec::new();
    if syntax.has_errors {
        result.push(Item::Gap(0..0));
        result.push(Item::ImportGap(0..0));
    }
    // Java translates Unicode escapes and ends line comments at a bare CR.
    // The grammar can miss imports and declarations after either one.
    let uncertain = source
        .as_bytes()
        .windows(2)
        .position(|pair| pair == br"\u" || (pair[0] == b'\r' && pair[1] != b'\n'));
    if let Some(start) = uncertain {
        result.push(Item::ImportGap(start..start + 1));
    }
    let intact = |end| uncertain.is_none_or(|offset| end <= offset);
    let mut package = None;
    // A nested type or anonymous class must not contribute methods to the enclosing class.
    let mut scopes: Vec<(usize, Option<Range<usize>>)> = Vec::new();
    for site in syntax.sites {
        while scopes
            .last()
            .is_some_and(|(end, _)| *end <= site.extent.start)
        {
            scopes.pop();
        }
        let name = site.name;
        let end = site.extent.end;
        if scopes.is_empty()
            && intact(name.end)
            && matches!(
                site.kind,
                Kind::Class | Kind::Interface | Kind::Record | Kind::Enum | Kind::Annotation
            )
        {
            if let Some(prefix) = &package {
                result.push(Item::ModuleName(format!(
                    "{prefix}.{}",
                    &source[name.clone()]
                )));
            }
        }
        match site.kind {
            Kind::Class if scopes.is_empty() => {
                scopes.push((end, Some(name.clone())));
                result.push(Item::Class(name));
            }
            Kind::Method => {
                result.push(match scopes.last() {
                    Some((_, Some(owner))) => Item::Method {
                        name,
                        owner: owner.clone(),
                    },
                    _ => Item::Gap(name),
                });
                scopes.push((end, None));
            }
            Kind::Class
            | Kind::Interface
            | Kind::Record
            | Kind::Enum
            | Kind::Annotation
            | Kind::Constructor => {
                result.push(Item::Gap(name));
                scopes.push((end, None));
            }
            Kind::ConstructorCall => scopes.push((end, None)),
            Kind::Package if intact(end) => {
                package = package_name(&tree, name.clone(), source);
                if package.is_none() {
                    result.push(Item::Gap(name));
                    result.push(Item::IncompleteNames(None));
                }
            }
            Kind::Import {
                is_static: false,
                wildcard: false,
            } if intact(end) => result.push(Item::Import(name)),
            Kind::Import { .. } | Kind::Module => result.push(Item::ImportGap(name)),
            Kind::Package | Kind::Call => {}
        }
    }
    if uncertain.is_some() || syntax.has_errors {
        result.push(Item::IncompleteNames(package));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_inventory_does_not_attribute_nested_methods_to_an_outer_class() {
        let source = "class A { class B { void nested() {} } void direct() {} }";
        let items = declarations(source).unwrap();
        assert!(
            matches!(items.as_slice(),
                [Item::Class(class), Item::Gap(nested_class), Item::Gap(nested_method), Item::Method { name, owner }]
                if &source[class.clone()] == "A" && owner == class && &source[name.clone()] == "direct"
                && &source[nested_class.clone()] == "B" && &source[nested_method.clone()] == "nested"
            ),
            "{items:?}"
        );
    }
}
