// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Locate Java syntax in one checked source without resolving names or launching a JVM.

use std::ops::Range;

use archkeel_facts::envelope::{CollectorFailure, Reply};
use archkeel_facts::request::JavaRequest;
use archkeel_syntax_inventory::Declaration as Item;
use tree_sitter::{Node, Parser, Tree};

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
        "method_declaration" => Kind::Method,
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

/// A region that can own methods or calls.
struct Scope {
    end: usize,
    /// The class that owns the methods written here.
    owner: Option<Range<usize>>,
    /// The published method that the calls written here name.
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
    // The body of an anonymous class is no part of the method around it.
    if node.kind() == "class_body"
        && node
            .parent()
            .is_some_and(|parent| parent.kind() == "object_creation_expression")
    {
        scopes.push(Scope::closed(node.end_byte()));
    }
}

/// Publish a method of a supported class. Only such a method is the caller of its calls.
fn method(scopes: &mut Vec<Scope>, name: Range<usize>, end: usize) -> Item {
    let owner = scopes.last().and_then(|scope| scope.owner.clone());
    let caller = owner.is_some().then(|| name.clone());
    scopes.push(Scope {
        end,
        owner: None,
        caller,
    });
    match owner {
        Some(owner) => Item::Method { name, owner },
        None => Item::SymbolGap(name),
    }
}

fn declarations(source: &str) -> Result<Vec<Item>, String> {
    let tree = parse(source).map_err(|error| format!("Java parser: {error:?}"))?;
    let mut result = Vec::new();
    // Java translates Unicode escapes and ends line comments at a bare CR.
    // The grammar can miss imports and declarations after either one.
    let uncertain = source
        .as_bytes()
        .windows(2)
        .position(|pair| pair == br"\u" || (pair[0] == b'\r' && pair[1] != b'\n'));
    if let Some(start) = uncertain {
        result.push(Item::ImportGap(
            start..start + 1,
            "A Java escape or line ending can hide a dependency".into(),
        ));
    }
    let intact = |end| uncertain.is_none_or(|offset| end <= offset);
    let mut package = None;
    // A nested type or anonymous class must not contribute methods to the enclosing class.
    let mut scopes: Vec<Scope> = Vec::new();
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
        }
        leave_and_enter(&mut scopes, node);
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
        match site.kind {
            Kind::Class if scopes.is_empty() => {
                scopes.push(Scope {
                    end,
                    owner: Some(name.clone()),
                    caller: None,
                });
                result.push(Item::Class(name));
            }
            Kind::Method => result.push(method(&mut scopes, name, end)),
            Kind::Class
            | Kind::Interface
            | Kind::Record
            | Kind::Enum
            | Kind::Annotation
            | Kind::Constructor => {
                result.push(Item::SymbolGap(name));
                scopes.push(Scope::closed(end));
            }
            Kind::Call | Kind::ConstructorCall => result.push(Item::Call {
                callee: match site.kind {
                    Kind::Call => site.extent.start..name.end,
                    _ => without_type_arguments(node).unwrap_or(name),
                },
                site: site.extent,
                caller: scopes.last().and_then(|scope| scope.caller.clone()),
            }),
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
mod tests {
    use super::*;

    #[test]
    fn flat_inventory_does_not_attribute_nested_methods_to_an_outer_class() {
        let source = "class A { class B { void nested() {} } void direct() {} }";
        let items = declarations(source).unwrap();
        assert!(
            matches!(items.as_slice(),
                [Item::ModuleName(module), Item::Class(class), Item::SymbolGap(nested_class), Item::SymbolGap(nested_method), Item::Method { name, owner }]
                if module == "A" && &source[class.clone()] == "A" && owner == class && &source[name.clone()] == "direct"
                && &source[nested_class.clone()] == "B" && &source[nested_method.clone()] == "nested"
            ),
            "{items:?}"
        );
    }

    #[test]
    fn calls_name_only_the_published_method_around_them() {
        let source = "class A { int f = field(); A() { ctor(); } void m() { x.a().b(); run(() -> lambda()); \
            new B(arg()) { int v = anonymous(); void n() { inner(); } }; after(); } \
            void o() { class L { void p() { local(); } } } }";
        let calls: Vec<_> = declarations(source)
            .unwrap()
            .into_iter()
            .filter_map(|item| match item {
                Item::Call { callee, caller, .. } => {
                    Some((&source[callee], caller.map(|name| &source[name])))
                }
                _ => None,
            })
            .collect();
        let m = Some("m");
        assert_eq!(
            calls,
            [
                ("field", None),
                ("ctor", None),
                ("x.a().b", m),
                ("x.a", m),
                ("run", m),
                ("lambda", m),
                ("B", m),
                ("arg", m),
                ("anonymous", None),
                ("inner", None),
                ("after", m),
                ("local", None),
            ]
        );
    }

    #[test]
    fn a_created_type_is_named_without_its_type_arguments() {
        let source = "class A { void m() { new ArrayList<String>(); new a.b.C<>(); } }";
        let callees: Vec<_> = declarations(source)
            .unwrap()
            .into_iter()
            .filter_map(|item| match item {
                Item::Call { callee, .. } => Some(&source[callee]),
                _ => None,
            })
            .collect();
        assert_eq!(callees, ["ArrayList", "a.b.C"]);
    }
}
