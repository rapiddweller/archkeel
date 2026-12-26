// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Locate Java syntax in one checked source without resolving names or launching a JVM.

use std::ops::Range;

use archkeel_facts::envelope::{CollectorFailure, Reply};
use archkeel_facts::request::JavaRequest;
use archkeel_facts::vocab::ClassKind;
use archkeel_syntax_inventory::{CallForm, Declaration as Item};
use tree_sitter::{Node, Parser, Tree};

mod escapes;
mod forms;
mod receivers;

/// Keep each part's evidence separate while checking names across its source inventory.
pub fn typed_replies(
    requests: Vec<(JavaRequest, &[String])>,
    candidates: Vec<String>,
) -> Result<Vec<Reply>, CollectorFailure> {
    archkeel_syntax_inventory::collect_parts(requests, candidates, declarations)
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
    /// A method declaration, or an element of an annotation type.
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
    let tree = parse(source)?;
    let mut sites = Vec::new();
    walk(&tree, |node| sites.extend(observe(node)));
    Ok(Syntax {
        has_errors: tree.root_node().has_error(),
        sites,
    })
}

fn parse(source: &str) -> Result<Tree, Failure> {
    u32::try_from(source.len()).map_err(|_| Failure::SourceTooLarge)?;
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .map_err(|_| Failure::Grammar)?;
    parser.parse(source, None).ok_or(Failure::Stopped)
}

fn walk(tree: &Tree, mut visit: impl FnMut(Node<'_>)) {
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
        "method_declaration" | "annotation_type_element_declaration" => Kind::Method,
        "constructor_declaration" | "compact_constructor_declaration" => Kind::Constructor,
        "method_invocation" => Kind::Call,
        _ => return None,
    })
}

fn in_package(package: Option<&str>, name: &str) -> String {
    match package {
        Some(prefix) => format!("{prefix}.{name}"),
        None => name.to_owned(),
    }
}

// Neither a qualified name nor a receiver proves a type binding.
fn reference(node: Node<'_>, source: &str, package: Option<&str>) -> Option<Item> {
    let span = node.byte_range();
    let qualified = match node.kind() {
        "scoped_type_identifier" if node.parent()?.kind() != "scoped_type_identifier" => true,
        "field_access"
            if node.parent()?.kind() != "field_access"
                && matches!(
                    node.child_by_field_name("object")?.kind(),
                    "identifier" | "field_access"
                ) =>
        {
            true
        }
        "scoped_identifier"
            if matches!(node.parent()?.kind(), "annotation" | "marker_annotation") =>
        {
            true
        }
        "type_identifier" if node.parent()?.kind() != "scoped_type_identifier" => false,
        "identifier" => {
            let parent = node.parent()?;
            match parent.kind() {
                "annotation" | "marker_annotation" | "method_reference" => false,
                "method_invocation" if parent.child_by_field_name("object") == Some(node) => false,
                _ => return None,
            }
        }
        _ => return None,
    };
    let text = &source[span.clone()];
    Some(if qualified {
        Item::ImportGap(
            span,
            format!("Qualified reference {text} has no proven target"),
        )
    } else {
        Item::ImplicitName(span, in_package(package, text))
    })
}

// `new a.B<C>()` calls `a.B`, as a Kotlin call does.
fn without_type_arguments(node: Node<'_>) -> Option<Range<usize>> {
    let written = node.child_by_field_name("type")?;
    (written.kind() == "generic_type")
        .then(|| written.named_child(0))?
        .map(|bare| bare.byte_range())
}

/// A region that can own declarations or calls.
struct Scope {
    end: usize,
    /// The published type that owns the members written here.
    owner: Option<Range<usize>>,
    /// The published method or constructor that the calls written here name.
    caller: Option<Range<usize>>,
}

impl Scope {
    fn closed(end: usize) -> Self {
        Self {
            end,
            owner: None,
            caller: None,
        }
    }
}

fn leave_and_enter(scopes: &mut Vec<Scope>, node: Node<'_>) {
    while scopes
        .last()
        .is_some_and(|scope| scope.end <= node.start_byte())
    {
        scopes.pop();
    }
    let end = node.end_byte();
    match node.kind() {
        // The body of an anonymous class or an enum constant is no part of the code around it.
        "class_body"
            if node.parent().is_some_and(|parent| {
                matches!(
                    parent.kind(),
                    "object_creation_expression" | "enum_constant"
                )
            }) =>
        {
            scopes.push(Scope::closed(end));
        }
        // A type in an initializer or a lambda is local, not a member of the type around it.
        "block" | "switch_block" if scopes.last().is_some_and(|scope| scope.owner.is_some()) => {
            scopes.push(Scope::closed(end));
        }
        _ => {}
    }
}

/// Publish a top-level type or a member type. No other file can name a local type.
fn class(scopes: &mut Vec<Scope>, name: Range<usize>, node: Node<'_>, kind: ClassKind) -> Item {
    let end = node.end_byte();
    let owner = scopes.last().map(|scope| scope.owner.clone());
    if owner == Some(None) {
        scopes.push(Scope::closed(end));
        return Item::SymbolGap(name);
    }
    scopes.push(Scope {
        end,
        owner: Some(name.clone()),
        caller: None,
    });
    Item::Class {
        name,
        kind,
        owner: owner.flatten(),
        supertypes: forms::supertypes(node),
        implicit_constructor: node.kind() == "record_declaration",
        accessors: forms::accessors(node),
    }
}

/// A written call of a method or constructor, and the form that its link reads.
fn call(
    (kind, name, extent): (Kind, Range<usize>, Range<usize>),
    node: Node<'_>,
    scopes: &[Scope],
    variables: &receivers::Variables,
    source: &str,
) -> Item {
    Item::Call {
        callee: match kind {
            Kind::Call => extent.start..name.end,
            _ => without_type_arguments(node).unwrap_or(name),
        },
        site: extent,
        caller: scopes.last().and_then(|scope| scope.caller.clone()),
        form: Some(forms::call_form(node, variables, source).unwrap_or(CallForm::Other)),
    }
}

/// Enter a member of a published type, or a gap. Only such a member is the caller of its calls.
fn member(scopes: &mut Vec<Scope>, name: Range<usize>, node: Node<'_>, constructor: bool) -> Item {
    let end = node.end_byte();
    let owner = scopes.last().and_then(|scope| scope.owner.clone());
    scopes.push(Scope {
        end,
        owner: None,
        caller: owner.is_some().then(|| name.clone()),
    });
    let parameters = forms::parameters(node);
    match owner {
        Some(owner) if constructor => Item::Constructor {
            name,
            owner,
            end,
            parameters,
        },
        Some(owner) => Item::Method {
            name,
            owner,
            end,
            parameters,
            modifiers: Some(forms::modifiers(node)),
        },
        None => Item::SymbolGap(name),
    }
}

fn declarations(source: &str) -> Result<Vec<Item>, String> {
    let tree = parse(source).map_err(|error| format!("Java parser: {error:?}"))?;
    let mut result = Vec::new();
    // The grammar can miss imports and declarations after an escape or a CR that javac reads.
    let uncertain = escapes::first_uncertain(&tree, source);
    if let Some(start) = uncertain {
        result.push(Item::ImportGap(
            start..start + 1,
            "A Java escape or line ending can hide a dependency".into(),
        ));
    }
    let intact = |end| uncertain.is_none_or(|offset| end <= offset);
    let mut package = None;
    let mut scopes: Vec<Scope> = Vec::new();
    let mut variables = receivers::Variables::default();
    walk(&tree, |node| {
        if node.is_error() || node.is_missing() {
            result.push(Item::Gap(node.byte_range()));
            result.push(Item::ImportGap(
                node.byte_range(),
                "Parser recovery can hide a dependency".into(),
            ));
            return;
        }
        if let Some(use_site) = reference(node, source, package.as_deref()) {
            result.push(use_site);
            result.extend(forms::qualified_type(node));
        }
        result.extend(forms::hiding(node).into_iter().map(Item::HiddenName));
        leave_and_enter(&mut scopes, node);
        variables.visit(node, source);
        let Some(site) = observe(node) else { return };
        let name = site.name;
        let end = site.extent.end;
        if scopes.is_empty()
            && intact(name.end)
            && matches!(
                site.kind,
                Kind::Class | Kind::Interface | Kind::Record | Kind::Enum | Kind::Annotation
            )
        {
            result.push(Item::ModuleName(in_package(
                package.as_deref(),
                &source[name.clone()],
            )));
        }
        if let Kind::Import {
            is_static,
            wildcard,
        } = site.kind
        {
            result.extend(forms::import_hiding(node, is_static, wildcard));
            let written = forms::imported_type(node, is_static, wildcard);
            result.extend(written.filter(|_| intact(end)));
        }
        match site.kind {
            Kind::Class | Kind::Record | Kind::Interface | Kind::Annotation | Kind::Enum => {
                let kind = match site.kind {
                    Kind::Interface | Kind::Annotation => ClassKind::Protocol,
                    Kind::Enum => ClassKind::Enum,
                    _ => ClassKind::Class,
                };
                let item = class(&mut scopes, name, node, kind);
                // A local type hides a type of the same name.
                if let Item::SymbolGap(local) = &item {
                    result.push(Item::HiddenName(local.clone()));
                }
                result.push(item);
            }
            Kind::Method | Kind::Constructor => {
                let constructor = site.kind == Kind::Constructor;
                result.push(member(&mut scopes, name, node, constructor));
            }
            Kind::Call | Kind::ConstructorCall => {
                let parts = (site.kind, name, site.extent);
                result.push(call(parts, node, &scopes, &variables, source));
            }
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
            } if intact(end)
                && qualified_name(node).is_some_and(|n| n.kind() == "scoped_identifier") =>
            {
                result.push(Item::Import(name))
            }
            Kind::Import { .. } | Kind::Module => result.push(Item::ImportGap(
                name,
                format!("Unresolved directive {}", &source[site.extent]),
            )),
            Kind::Package => {}
        }
    });
    if uncertain.is_some() || tree.root_node().has_error() {
        result.push(Item::IncompleteNames(package));
    }
    Ok(result)
}

#[cfg(test)]
#[path = "../tests/unit/lib_tests.rs"]
mod tests;
