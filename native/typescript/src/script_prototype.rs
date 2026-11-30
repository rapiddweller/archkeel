// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The values that may be a prototype that the global object inherits from (#1527, AD-768).
//!
//! The global object inherits members such as `dispatchEvent` from `EventTarget.prototype` and
//! `toString` from `Object.prototype`. A write through such a prototype changes the global as a
//! write through the window does. A prototype that escapes and a write through it with a run-time
//! key write an unknown global, and a new `__proto__` of a value is an
//! amplifier form (AD-540). Only a
//! class that the file declares and never writes again has a prototype that is no platform
//! prototype. A named write through a prototype blocks the global of that name already (AD-460).

use tree_sitter::Node;

use crate::kinds::{F, K};
use crate::script_syntax::Producer;
use crate::script_tree::Tree;
use crate::script_window::{cooked, Written};
use crate::tree::cx::Cx;

/// The member names that give a prototype of their object.
const PROTOTYPE: &str = "prototype";
const PROTO: &str = "__proto__";

impl<'x, 'a, 't> Producer<'x, 'a, 't> {
    /// A prototype of the global object that leaves its place: passed, stored or returned. A
    /// member read, an element and a comparison give no prototype to anyone.
    pub(crate) fn prototype_escape(&self, node: Node<'t>, value: Node<'t>) -> bool {
        self.platform_prototype(value) && self.escapes(node, false)
    }

    /// A write target that changes a prototype of the global object. `p[k] = v` with a run-time
    /// key on such a prototype is direct. `x.__proto__ = v`
    /// an amplifier, as each write through such a value is (AD-766): the value is the window only
    /// with a host entry.
    pub(crate) fn prototype_write(&self, target: Node<'t>) -> Option<Written> {
        let tree = self.tree;
        let target = Cx::unwrapped(&tree.cx, target);
        if !matches!(
            Node::kind(&target),
            "member_expression" | "subscript_expression"
        ) {
            return None;
        }
        let keyed = Node::kind(&target) == "subscript_expression"
            && self
                .runtime_object(target)
                .is_some_and(|object| self.platform_prototype(object));
        if keyed {
            return Some(Written::Unknown);
        }
        let proto = self.member_key(target).as_deref() == Some(PROTO);
        proto.then_some(Written::Amplified)
    }

    /// The value may be a prototype of the global object: `X.prototype` of a name that is no
    /// class of the file, `x.__proto__` on any value, and a call of a member `getPrototypeOf`.
    fn platform_prototype(&self, node: Node<'t>) -> bool {
        let tree = self.tree;
        let node = Cx::unwrapped(&tree.cx, node);
        if tree.in_type(node) {
            return false;
        }
        match Node::kind(&node) {
            "member_expression" | "subscript_expression" => {
                let object = Tree::field(tree, node, F::Object).map(|o| Cx::unwrapped(&tree.cx, o));
                match self.member_key(node).as_deref() {
                    Some(PROTO) => true,
                    Some(PROTOTYPE) => !object.is_some_and(|o| self.local_class(o)),
                    _ => false,
                }
            }
            "call_expression" => Tree::field(tree, node, F::Function)
                .map(|callee| Cx::unwrapped(&tree.cx, callee))
                .and_then(|callee| self.member_key(callee))
                .is_some_and(|name| name == "getPrototypeOf"),
            _ => false,
        }
    }

    /// The cooked name of a dotted member or of a literal key. A name with an escape that is not
    /// plain is unknown, and an unknown name can be any of them, so it is the text `__proto__`.
    fn member_key(&self, node: Node<'t>) -> Option<String> {
        let tree = self.tree;
        match Node::kind(&node) {
            "member_expression" => {
                let property = Tree::text(tree, Tree::field(tree, node, F::Property)?);
                Some(cooked(&property).unwrap_or_else(|| PROTO.to_owned()))
            }
            "subscript_expression" => self.text_of(Tree::field(tree, node, F::Index)?),
            _ => None,
        }
    }

    /// A name that the file binds once to a class and never writes again. The `prototype` of a
    /// class can be neither written nor redefined, so it stays the new object of the class. The
    /// `prototype` of a function can be written, so a function is no such class.
    fn local_class(&self, object: Node<'t>) -> bool {
        let tree = self.tree;
        if Node::kind(&object) != "identifier" {
            return false;
        }
        let expression = self
            .sole_value(object)
            .is_some_and(|value| matches!(tree.k(value), K::Class | K::ClassExpression));
        expression || self.index.class_declaration(tree, object).is_some()
    }
}
