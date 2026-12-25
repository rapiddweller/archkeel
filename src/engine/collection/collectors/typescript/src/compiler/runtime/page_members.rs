// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Hold a browser member that the closed table does not allow.
//!
//! The compiler decides which declaration a member has. Its DOM library supplies the member names,
//! so an unproven receiver is compared with every browser member and not with a list of sinks.

use std::collections::HashMap;

use tsrs_ast::{Kind, Node, Symbol, SymbolFlags};
use tsrs_checker::{Checker, Type, TypeFlags};
use tsrs_core::P;

use super::bindings::Bindings;
use super::page_elements::{inert_attribute, inert_element, inert_type};
use super::page_library::{Library, allowed, declared_name};
use super::syntax::{identifier, member, of_kind, receiver, unwrap};
use crate::compiler::inputs::installed;

impl Library {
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
            Kind::CallExpression => self.held_reflection(bindings, node),
            Kind::Identifier if runs_text(node.text()) || node.text() == "Reflect" => (bindings
                .free(node)
                && !project_value(bindings.symbol(node))
                && !compared(node)
                && !prototype_read(node))
            .then(|| node.text()),
            Kind::Identifier if timer(bindings, node) => None,
            Kind::Identifier => held_global(bindings, node),
            Kind::NewExpression => held_global(bindings, unwrap(node.expression()?)),
            Kind::BindingElement => self.held_binding(bindings, node),
            _ => self.held_member(bindings, node, write, value),
        }
    }

    fn held_reflection(&self, bindings: &mut Bindings<'_>, node: P<Node>) -> Option<&'static str> {
        let (root, object, name) = reflective_read(node)?;
        if !bindings.free(root) {
            return None;
        }
        let checker = bindings.checker();
        let owner = checker.get_type_at_location(object);
        let Some(name) = name else {
            let used = root.text() == "Reflect";
            return self.held_computed(checker, owner, used);
        };
        if name == "constructor" {
            return may_be_function(checker, owner).then_some(name);
        }
        let apparent = checker.get_apparent_type_exported(owner);
        let symbol = checker.get_property_of_type_exported(apparent, name);
        // A descriptor also gives the setter, so it can write.
        let write = member(unwrap(node.expression()?)) != Some("get");
        ((self.methods.contains(name) || write && self.properties.contains(name))
            && self.open(checker, symbol, name, owner, write))
        .then_some(name)
    }

    fn held_computed(
        &self,
        checker: &mut Checker,
        owner: P<Type>,
        used: bool,
    ) -> Option<&'static str> {
        (self.page_type(checker, owner, used) || has_signatures(checker, owner))
            .then_some("[computed]")
    }

    fn held_binding(&self, bindings: &mut Bindings<'_>, node: P<Node>) -> Option<&'static str> {
        let name = binding_name(node)?;
        let checker = bindings.checker();
        let owner = checker.get_type_at_location(node.parent()?);
        if name == "constructor" {
            return may_be_function(checker, owner).then_some(name);
        }
        if name.starts_with("getOwnPropertyDescriptor") {
            return Some(name);
        }
        let symbol = checker.get_property_of_type_exported(owner, name);
        self.open(checker, symbol, name, owner, false)
            .then_some(name)
    }

    fn held_member(
        &self,
        bindings: &mut Bindings<'_>,
        node: P<Node>,
        write: bool,
        value: Option<P<Node>>,
    ) -> Option<&'static str> {
        let object = receiver(node)?;
        if bindings.window_chain(object) {
            // The root rule already decides a member of the global object.
            return None;
        }
        let Some(name) = member(node) else {
            let checker = bindings.checker();
            let owner = checker.get_type_at_location(object);
            return self.held_computed(checker, owner, write || called(node));
        };
        if reflective_name(node, name) {
            return bindings.free(unwrap(object)).then_some(name);
        }
        if name == "constructor" {
            if compared(node) || name_read(node) {
                return None;
            }
            let checker = bindings.checker();
            let owner = checker.get_type_at_location(object);
            return may_be_function(checker, owner).then_some(name);
        }
        if harmless(node, name, value) || compared(node) || timer(bindings, node) {
            return None;
        }
        let at = match node.kind() {
            Kind::PropertyAccessExpression => node.name()?,
            _ => node.as_element_access_expression().argument_expression(),
        };
        let symbol = bindings.symbol(at);
        let checker = bindings.checker();
        let owner = checker.get_type_at_location(object);
        // Each text of an attribute node is the attribute value.
        let attribute = write && owner.symbol().is_some_and(|s| s.name() == "Attr");
        (attribute || self.open(checker, symbol, name, owner, write)).then_some(name)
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
}

/// A free global function or class that the table does not allow.
fn held_global(bindings: &mut Bindings<'_>, target: P<Node>) -> Option<&'static str> {
    (bindings.free(target) && !project_value(bindings.symbol(target))).then(|| target.text())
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
