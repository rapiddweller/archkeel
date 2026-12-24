// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Hold a browser member that the closed table does not allow.
//!
//! The compiler decides which declaration a member has. Its DOM library supplies the member names,
//! so an unproven receiver is compared with every browser member and not with a list of sinks.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tsrs_ast::{Kind, Node, Symbol, SymbolFlags};
use tsrs_checker::{Checker, Type, TypeFlags};
use tsrs_compiler::{Context, ProgramOptions, new_compiler_host, new_program};
use tsrs_core::{CompilerOptions, P, Tristate};
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::{bundled, vfstest};

use super::bindings::Bindings;
use super::page_table::{ALLOWED, ANYWHERE, Members, inert_attribute, inert_element, inert_type};
use super::syntax::{identifier, member, of_kind, receiver, unwrap};
use crate::compiler::inputs::{ROOT, Result, installed};

/// The members of the DOM library that the table does not allow.
pub(in crate::compiler) struct Library {
    interfaces: HashSet<&'static str>,
    methods: HashSet<&'static str>,
    properties: HashSet<&'static str>,
    functions: HashSet<&'static str>,
    /// Each interface that can be a part of the page, with all its members.
    page: HashMap<&'static str, HashSet<&'static str>>,
    /// The members of a page interface that the table does not allow.
    page_methods: HashSet<&'static str>,
    page_properties: HashSet<&'static str>,
}

/// Each object that holds or changes the page inherits from one of these interfaces.
const PAGE_ROOTS: [&str; 5] = ["Node", "Window", "Location", "Range", "NamedNodeMap"];

/// The declared members of an interface and the interfaces that it extends.
#[derive(Default)]
struct Shape {
    members: Vec<(&'static str, bool)>,
    bases: Vec<&'static str>,
}

fn ancestors(shapes: &HashMap<&'static str, Shape>, start: &'static str) -> Vec<&'static str> {
    let mut found = vec![start];
    let mut at = 0;
    while let Some(&name) = found.get(at) {
        for &base in shapes.get(name).map_or(&[][..], |s| &s.bases) {
            if !found.contains(&base) {
                found.push(base);
            }
        }
        at += 1;
    }
    found
}

fn allowed(interface: &str, name: &str) -> bool {
    ANYWHERE.contains(&name)
        || ALLOWED
            .iter()
            .find(|(known, _)| *known == interface)
            .is_some_and(|(_, members)| match members {
                Members::All => true,
                Members::Only(names) => names.contains(&name),
            })
}

fn declared_name(node: P<Node>) -> Option<&'static str> {
    node.name()
        .filter(|n| matches!(n.kind(), Kind::Identifier | Kind::StringLiteral))
        .map(|n| n.text())
}

impl Library {
    pub(in crate::compiler) fn read(context: &Context) -> Result<Self> {
        let name = format!("{}/lib.dom.d.ts", bundled::lib_path());
        let options = CompilerOptions {
            no_lib: Tristate::True,
            no_resolve: Tristate::True,
            types: Some(Vec::new()),
            ..Default::default()
        };
        let line = new_parsed_command_line(
            P::new(options),
            vec![name.clone()],
            Vec::new(),
            Default::default(),
        );
        let files = bundled::wrap_fs(vfstest::from_map([("/work/x", Vec::new())], true));
        let host = new_compiler_host(
            ROOT,
            Arc::new(files),
            &bundled::lib_path(),
            None,
            None,
            None,
        );
        let mut settings = ProgramOptions::new(P::new(line), host);
        settings.single_threaded = Tristate::True;
        let program = new_program(context, settings).map_err(|e| e.to_string())?;
        let source = program
            .get_source_file(&name)
            .ok_or("missing DOM library")?;
        let mut library = Self {
            interfaces: HashSet::new(),
            methods: HashSet::new(),
            properties: HashSet::new(),
            functions: HashSet::new(),
            page: HashMap::new(),
            page_methods: HashSet::new(),
            page_properties: HashSet::new(),
        };
        let mut shapes: HashMap<&'static str, Shape> = HashMap::new();
        for &statement in source.statements().nodes() {
            let Some(owner) = declared_name(statement) else {
                continue;
            };
            match statement.kind() {
                Kind::InterfaceDeclaration => {
                    library.interfaces.insert(owner);
                    let shape = shapes.entry(owner).or_default();
                    shape
                        .members
                        .extend(statement.members().iter().filter_map(|&m| {
                            Some((declared_name(m)?, m.kind() == Kind::MethodSignature))
                        }));
                    shape.bases.extend(
                        tsrs_ast::get_extends_heritage_clause_elements(statement)
                            .iter()
                            .filter_map(|&base| {
                                identifier(tsrs_ast::get_heritage_clause_element_name(base))
                            }),
                    );
                    for &item in statement.members() {
                        let Some(name) = declared_name(item).filter(|n| !allowed(owner, n)) else {
                            continue;
                        };
                        match item.kind() {
                            Kind::MethodSignature => library.methods.insert(name),
                            _ => library.properties.insert(name),
                        };
                    }
                }
                Kind::FunctionDeclaration if !allowed("Window", owner) => {
                    library.functions.insert(owner);
                }
                _ => {}
            }
        }
        for &name in shapes.keys() {
            let line = ancestors(&shapes, name);
            if !line.iter().any(|base| PAGE_ROOTS.contains(base)) {
                continue;
            }
            let mut all = HashSet::new();
            for base in line {
                for &(item, method) in shapes.get(base).map_or(&[][..], |s| &s.members) {
                    all.insert(item);
                    if !allowed(base, item) {
                        if method {
                            library.page_methods.insert(item);
                        } else {
                            library.page_properties.insert(item);
                        }
                    }
                }
            }
            library.page.insert(name, all);
        }
        Ok(library)
    }

    /// The name of `node` when a browser member of that name is not allowed. `None` for a key
    /// that the source does not state is an open name.
    pub(super) fn candidate(&self, node: P<Node>, write: bool) -> bool {
        match node.kind() {
            Kind::CallExpression => reflective_read(node).is_some(),
            Kind::PropertyAccessExpression | Kind::ElementAccessExpression => match member(node) {
                Some("constructor") => !write,
                Some(name) if reflective_name(node, name) => !called(node),
                Some(name) => {
                    self.methods.contains(name) || write && self.properties.contains(name)
                }
                None => node.kind() == Kind::ElementAccessExpression,
            },
            Kind::BindingElement => binding_name(node).is_some_and(|name| {
                matches!(
                    name,
                    "constructor" | "getOwnPropertyDescriptor" | "getOwnPropertyDescriptors"
                ) || self.methods.contains(name)
            }),
            Kind::Identifier => {
                (self.functions.contains(node.text())
                    || runs_text(node.text())
                    || node.text() == "Reflect" && !is_receiver(node))
                    && tsrs_ast::is_expression_node(node)
                    && node.parent().is_none_or(|p| {
                        p.kind() != Kind::TypeQuery
                            && !(p.kind() == Kind::PropertyAccessExpression
                                && p.name() == Some(node))
                    })
            }
            Kind::NewExpression => node
                .expression()
                .and_then(|n| identifier(unwrap(n)))
                .is_some_and(|name| self.interfaces.contains(name) && !allowed(name, "")),
            _ => false,
        }
    }

    /// The member name to report when the operation is not proven harmless.
    pub(super) fn held(
        &self,
        bindings: &mut Bindings<'_>,
        node: P<Node>,
        write: bool,
        value: Option<P<Node>>,
    ) -> Option<&'static str> {
        match node.kind() {
            Kind::CallExpression => {
                let (root, object, name) = reflective_read(node)?;
                if !bindings.free(root) {
                    return None;
                }
                let checker = bindings.checker();
                let owner = checker.get_type_at_location(object);
                match name {
                    Some("constructor") => may_be_function(checker, owner).then_some("constructor"),
                    Some(name) => {
                        let apparent = checker.get_apparent_type_exported(owner);
                        let symbol = checker.get_property_of_type_exported(apparent, name);
                        // A descriptor also gives the setter, so it can write.
                        let write = member(unwrap(node.expression()?)) != Some("get");
                        ((self.methods.contains(name) || write && self.properties.contains(name))
                            && self.open(checker, symbol, name, owner, write))
                        .then_some(name)
                    }
                    None => {
                        let used = root.text() == "Reflect";
                        (self.page_type(checker, owner, used) || has_signatures(checker, owner))
                            .then_some("[computed]")
                    }
                }
            }
            Kind::Identifier if runs_text(node.text()) || node.text() == "Reflect" => (bindings
                .free(node)
                && !project_value(bindings.symbol(node))
                && !compared(node)
                && !prototype_read(node))
            .then(|| node.text()),
            Kind::Identifier | Kind::NewExpression => {
                let target = if node.kind() == Kind::Identifier {
                    if timer(bindings, node) {
                        return None;
                    }
                    node
                } else {
                    unwrap(node.expression()?)
                };
                (bindings.free(target) && !project_value(bindings.symbol(target)))
                    .then(|| target.text())
            }
            Kind::BindingElement => {
                let name = binding_name(node)?;
                let owner = bindings.checker().get_type_at_location(node.parent()?);
                if name == "constructor" {
                    return may_be_function(bindings.checker(), owner).then_some(name);
                }
                if name.starts_with("getOwnPropertyDescriptor") {
                    return Some(name);
                }
                let symbol = bindings
                    .checker()
                    .get_property_of_type_exported(owner, name);
                self.open(bindings.checker(), symbol, name, owner, false)
                    .then_some(name)
            }
            _ => {
                let object = receiver(node)?;
                if bindings.window_chain(object) {
                    // The root rule already decides a member of the global object.
                    return None;
                }
                let Some(name) = member(node) else {
                    let owner = bindings.checker().get_type_at_location(object);
                    let used = write || called(node);
                    let checker = bindings.checker();
                    return (self.page_type(checker, owner, used)
                        || has_signatures(checker, owner))
                    .then_some("[computed]");
                };
                if let Some(root) = Some(unwrap(object)).filter(|_| reflective_name(node, name)) {
                    return bindings.free(root).then_some(name);
                }
                if name == "constructor" {
                    if compared(node) || name_read(node) {
                        return None;
                    }
                    let owner = bindings.checker().get_type_at_location(object);
                    return may_be_function(bindings.checker(), owner).then_some(name);
                }
                if harmless(node, name, value) || compared(node) || timer(bindings, node) {
                    return None;
                }
                let at = match node.kind() {
                    Kind::PropertyAccessExpression => node.name()?,
                    _ => node.as_element_access_expression().argument_expression(),
                };
                let symbol = bindings.symbol(at);
                let owner = bindings.checker().get_type_at_location(object);
                if write && owner.symbol().is_some_and(|s| s.name() == "Attr") {
                    // Each text of an attribute node is the attribute value.
                    return Some(name);
                }
                self.open(bindings.checker(), symbol, name, owner, write)
                    .then_some(name)
            }
        }
    }

    /// True unless each declaration of the member is harmless. A member without a declaration has
    /// an unproven owner: it is held when a page object has a held member of that name.
    fn open(
        &self,
        checker: &mut Checker,
        symbol: Option<P<Symbol>>,
        name: &str,
        owner: P<Type>,
        write: bool,
    ) -> bool {
        let Some(symbol) = symbol.filter(|s| !s.declarations().is_empty()) else {
            return self.page_held(name, write);
        };
        symbol.declarations().iter().any(|&declaration| {
            self.open_declaration(checker, symbol, declaration, name, owner, write)
        })
    }

    fn open_declaration(
        &self,
        checker: &mut Checker,
        symbol: P<Symbol>,
        declaration: P<Node>,
        name: &str,
        owner: P<Type>,
        write: bool,
    ) -> bool {
        let Some(parent) = declaration.parent() else {
            return true;
        };
        let used = write || declaration.kind() == Kind::MethodSignature;
        match parent.kind() {
            Kind::InterfaceDeclaration
                if declared_name(parent).is_some_and(|n| self.interfaces.contains(n)) =>
            {
                used && !allowed(declared_name(parent).unwrap_or_default(), name)
            }
            // A project type can describe a page object by its shape.
            Kind::InterfaceDeclaration | Kind::TypeLiteral => {
                own(declaration)
                    && self.page_held(name, write)
                    && (used || callable(checker, symbol))
                    && self.fits_page(checker, owner)
            }
            Kind::SourceFile => {
                !own(declaration) && !allowed("Window", name) && self.functions.contains(name)
            }
            _ => false,
        }
    }

    /// A page object runs code by a method or by a write, never by a read of a property.
    fn page_held(&self, name: &str, write: bool) -> bool {
        self.page_methods.contains(name) || write && self.page_properties.contains(name)
    }

    /// True when a page interface has every required member of the type.
    fn fits_page(&self, checker: &mut Checker, owner: P<Type>) -> bool {
        let owner = checker.get_apparent_type_exported(owner);
        if owner.flags().contains(TypeFlags::Union) {
            return owner
                .types()
                .iter()
                .any(|&part| self.fits_page(checker, part));
        }
        let required: Vec<_> = checker
            .get_properties_of_type_exported(owner)
            .iter()
            .filter(|p| !p.flags().contains(SymbolFlags::Optional))
            .map(|p| p.name())
            .collect();
        self.page
            .values()
            .any(|members| required.iter().all(|name| members.contains(name)))
    }

    /// `used` is true when the element is written or called: only then an unproven owner is held.
    fn page_type(&self, checker: &mut Checker, owner: P<Type>, used: bool) -> bool {
        let owner = checker.get_apparent_type_exported(owner);
        if owner.flags().contains(TypeFlags::Any) {
            return used;
        }
        if owner
            .flags()
            .intersects(TypeFlags::Union | TypeFlags::Intersection)
        {
            return owner
                .types()
                .iter()
                .any(|&part| self.page_type(checker, part, used));
        }
        owner.symbol().is_some_and(|symbol| {
            self.interfaces.contains(symbol.name())
                && !ALLOWED.iter().any(|(known, members)| {
                    *known == symbol.name() && matches!(members, Members::All)
                })
        })
    }
}

/// The global functions that turn a text into code.
fn runs_text(name: &str) -> bool {
    matches!(name, "Function" | "eval")
}

/// `Function.prototype` reads an object that starts no code by itself.
fn prototype_read(node: P<Node>) -> bool {
    of_kind(node.parent(), Kind::PropertyAccessExpression)
        .is_some_and(|p| p.expression() == Some(node) && member(p) == Some("prototype"))
}

/// `x.constructor.name` reads a text.
fn name_read(node: P<Node>) -> bool {
    of_kind(node.parent(), Kind::PropertyAccessExpression)
        .is_some_and(|p| p.expression() == Some(node) && member(p) == Some("name"))
}

fn is_receiver(node: P<Node>) -> bool {
    of_kind(node.parent(), Kind::PropertyAccessExpression)
        .is_some_and(|p| p.expression() == Some(node))
}

/// `Reflect.get` and the functions of `Object` that read a member without its written access.
fn reflective_name(node: P<Node>, name: &str) -> bool {
    matches!(
        (receiver(node).map(unwrap).and_then(identifier), name),
        (Some("Reflect"), "get" | "getOwnPropertyDescriptor")
            | (
                Some("Object"),
                "getOwnPropertyDescriptor" | "getOwnPropertyDescriptors"
            )
    )
}

/// A read of a member by its name: the root object, the owner of the member and the name.
fn reflective_read(node: P<Node>) -> Option<(P<Node>, P<Node>, Option<&'static str>)> {
    let call = of_kind(Some(node), Kind::CallExpression)?;
    let callee = unwrap(call.expression()?);
    let root = unwrap(receiver(callee)?);
    let object = call.arguments().first().copied().map(unwrap)?;
    let named = match (identifier(root)?, member(callee)?) {
        ("Reflect", "get" | "getOwnPropertyDescriptor")
        | ("Object", "getOwnPropertyDescriptor") => true,
        ("Object", "getOwnPropertyDescriptors" | "entries" | "values") => false,
        _ => return None,
    };
    let name = call
        .arguments()
        .get(1)
        .copied()
        .map(unwrap)
        .filter(|&n| named && tsrs_ast::is_string_literal_like(n))
        .map(|n| n.text());
    Some((root, object, name))
}

fn has_signatures(checker: &mut Checker, owner: P<Type>) -> bool {
    let owner = checker.get_apparent_type_exported(owner);
    if owner.flags().contains(TypeFlags::Union) {
        return owner
            .types()
            .iter()
            .any(|&part| has_signatures(checker, part));
    }
    !checker.get_call_signatures(owner).is_empty()
        || !checker
            .get_signatures_of_type_exported(owner, tsrs_checker::SignatureKind::Construct)
            .is_empty()
}

/// The constructor of a function makes code from a text. Only a proven other owner is free: an
/// instance of a class, an object literal, a primitive value or a library object.
fn may_be_function(checker: &mut Checker, owner: P<Type>) -> bool {
    let owner = checker.get_apparent_type_exported(owner);
    if owner
        .flags()
        .intersects(TypeFlags::Union | TypeFlags::Intersection)
    {
        return owner
            .types()
            .iter()
            .any(|&part| may_be_function(checker, part));
    }
    if has_signatures(checker, owner) {
        return true;
    }
    !owner.symbol().is_some_and(|symbol| {
        let library = symbol.declarations().iter().all(|&d| !own(d))
            && !matches!(
                symbol.name(),
                "Function" | "CallableFunction" | "NewableFunction" | "Object"
            );
        symbol
            .flags()
            .intersects(SymbolFlags::Class | SymbolFlags::ObjectLiteral)
            || symbol.flags().contains(SymbolFlags::Interface) && library
    })
}

fn own(declaration: P<Node>) -> bool {
    tsrs_ast::get_source_file_of_node(declaration)
        .is_some_and(|f| f.file_name().starts_with("/work/") && !installed(f.file_name()))
}

/// True when the value of the member can be called, or when its type is not known.
fn callable(checker: &mut Checker, symbol: P<Symbol>) -> bool {
    let value = checker.get_type_of_symbol_exported(symbol);
    let value = checker.get_non_nullable_type(value);
    value.flags().contains(TypeFlags::Any) || !checker.get_call_signatures(value).is_empty()
}

fn project_value(symbol: Option<P<Symbol>>) -> bool {
    symbol.is_some_and(|s| s.declarations().iter().any(|&d| own(d)))
}

fn binding_name(node: P<Node>) -> Option<&'static str> {
    of_kind(node.parent(), Kind::ObjectBindingPattern)?;
    let name = node.property_name_or_name()?;
    matches!(name.kind(), Kind::Identifier | Kind::StringLiteral).then(|| name.text())
}

fn called(node: P<Node>) -> bool {
    let mut outer = node;
    while let Some(parent) = outer.parent().filter(|&p| unwrap(p) == node) {
        outer = parent;
    }
    outer.parent().is_some_and(|p| {
        matches!(p.kind(), Kind::CallExpression | Kind::NewExpression)
            && p.expression() == Some(outer)
    })
}

/// An operand of a comparison or of `typeof`: the value of the member goes nowhere.
fn compared(node: P<Node>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        Kind::TypeOfExpression => true,
        Kind::BinaryExpression => matches!(
            parent.as_binary_expression().operator_token().kind(),
            Kind::InstanceOfKeyword
                | Kind::EqualsEqualsEqualsToken
                | Kind::ExclamationEqualsEqualsToken
                | Kind::EqualsEqualsToken
                | Kind::ExclamationEqualsToken
        ),
        _ => false,
    })
}

/// A timer call that starts a function. The root rule already decides a call by the bare name.
fn timer(bindings: &mut Bindings<'_>, node: P<Node>) -> bool {
    let bare = identifier(node);
    if !matches!(
        bare.or_else(|| member(node)),
        Some("setTimeout" | "setInterval")
    ) {
        return false;
    }
    of_kind(node.parent(), Kind::CallExpression)
        .filter(|call| call.expression() == Some(node))
        .is_some_and(|call| {
            bare.is_some()
                || call
                    .arguments()
                    .first()
                    .copied()
                    .map(unwrap)
                    .is_some_and(|f| bindings.is_function_value(f))
        })
}

/// A direct call or a write whose literal argument is in the table.
fn harmless(node: P<Node>, name: &str, value: Option<P<Node>>) -> bool {
    let literal = |n: P<Node>| tsrs_ast::is_string_literal_like(n).then(|| n.text());
    if let Some(value) = value {
        return name == "innerHTML"
            && literal(unwrap(value)).is_some_and(|text| !text.contains(['<', '&']));
    }
    let Some(call) =
        of_kind(node.parent(), Kind::CallExpression).filter(|c| c.expression() == Some(node))
    else {
        return false;
    };
    let argument = |at: usize| {
        call.arguments()
            .get(at)
            .copied()
            .map(unwrap)
            .and_then(literal)
    };
    match name {
        "createElement" => call.arguments().len() == 1 && argument(0).is_some_and(inert_element),
        "createElementNS" => call.arguments().len() == 2 && argument(1).is_some_and(inert_element),
        "setAttribute" => argument(0).is_some_and(|attribute| {
            inert_attribute(attribute) || attribute == "type" && argument(1).is_some_and(inert_type)
        }),
        "removeAttribute" | "toggleAttribute" => argument(0).is_some_and(inert_attribute),
        "execCommand" => argument(0).is_some_and(|c| matches!(c, "copy" | "cut" | "selectAll")),
        _ => false,
    }
}

pub(super) type Writes = HashMap<P<Node>, Option<P<Node>>>;
