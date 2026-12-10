// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The writes that replace a global in one program outside the scan roots (#1546). The reader is syntactic and local to the program: it needs no scope facts of
//! the scan, because the file is no module of the scan.

use std::collections::HashMap;

use tree_sitter::Node;

use crate::outside_names::{
    all_nodes, binding, collect_tree, named_children, opaque_scope, opaque_target, shown_receiver,
    target_root, unwrapped, write_target, Binding, NodeEntry,
};
use crate::source::{Source, Span};
use crate::source_input::is_window_name;

#[path = "outside_sites.rs"]
mod sites;
pub(crate) use sites::{global_accesses, global_accesses_with_source, runtime_site, runtime_sites};

/// A written operation and the span of its target.
pub(crate) struct Found {
    pub span: Span,
    pub target: std::ops::Range<usize>,
    pub opaque: bool,
    pub dynamic: bool,
}

impl Found {
    fn global(span: Span, node: Node) -> Self {
        Found {
            span,
            target: node.byte_range(),
            opaque: false,
            dynamic: false,
        }
    }
}

/// The members of `Object` and `Reflect` that write members of their first argument (AD-766).
const REFLECTIVE: [(&str, &str); 7] = [
    ("Object", "assign"),
    ("Object", "defineProperty"),
    ("Object", "defineProperties"),
    ("Object", "setPrototypeOf"),
    ("Reflect", "set"),
    ("Reflect", "defineProperty"),
    ("Reflect", "setPrototypeOf"),
];

struct Reader<'s, 'tree> {
    source: &'s Source<'s>,
    bytes: &'s [u8],
    declared: HashMap<&'s str, Vec<Binding<'tree>>>,
    reassigned: HashMap<&'s str, Vec<Node<'tree>>>,
}

/// Writes that replace a global, with module scope selected by syntax or the page.
pub(crate) fn writes_of(root: Node, bytes: &[u8], module: bool) -> Vec<Found> {
    let source = Source::new(bytes);
    writes_of_with_source(root, &source, module)
}

/// Writes that replace a global using a prebuilt `Source`.
pub(crate) fn writes_of_with_source(root: Node, source: &Source<'_>, module: bool) -> Vec<Found> {
    let bytes = source.data;
    let mut reader = Reader {
        source,
        bytes,
        declared: HashMap::new(),
        reassigned: HashMap::new(),
    };
    let entries = collect_tree(root);
    let calls = crate::outside_dynamic::calls(&entries, bytes);
    let eval_scopes: Vec<_> = calls
        .iter()
        .filter_map(|&(idx, eval)| eval.then(|| entries[idx].exec_scope).flatten())
        .map(|scope_idx| entries[scope_idx].node)
        .collect();
    let lang = root.language();
    let id = |name| lang.id_for_node_kind(name, true);
    let assign_ids = [
        id("assignment_expression"),
        id("augmented_assignment_expression"),
        id("update_expression"),
    ];
    let (id_for_in, id_call, id_ident, id_shorthand) = (
        id("for_in_statement"),
        id("call_expression"),
        id("identifier"),
        id("shorthand_property_identifier_pattern"),
    );
    reader.record_declarations(&entries, id_ident, id_shorthand, assign_ids);
    let mut found = Vec::new();
    for (idx, _) in calls {
        let node = entries[idx].node;
        let callee = node
            .child_by_field_name("function")
            .or_else(|| node.child_by_field_name("constructor"))
            .unwrap_or(node);
        let mut operation = Found::global(reader.source.span(node, None), callee);
        operation.dynamic = true;
        found.push(operation);
    }
    let module = module
        || named_children(root)
            .iter()
            .any(|top| matches!(Node::kind(top), "import_statement" | "export_statement"));
    if !module {
        found.extend(reader.script_bindings(root));
    }
    for entry in &entries {
        let node = entry.node;
        let k = node.kind_id();
        let (target, is_for_in, script_var_loop) =
            if let Some(t) = write_target(node, k, assign_ids) {
                (t, false, false)
            } else if k == id_for_in {
                let script_var = !module
                    && node
                        .child_by_field_name("kind")
                        .is_some_and(|k| k.kind() == "var")
                    && entry
                        .exec_scope
                        .is_some_and(|s| entries[s].node.kind() == "program");
                let Some(t) = (script_var || node.child_by_field_name("kind").is_none())
                    .then(|| node.child_by_field_name("left"))
                    .flatten()
                else {
                    continue;
                };
                (t, true, script_var)
            } else if k == id_call {
                if let Some((mut write, uncertain)) = reader.reflective_call(node) {
                    write.opaque = uncertain || opaque_scope(entry, &eval_scopes);
                    found.push(write);
                }
                continue;
            } else {
                continue;
            };
        let in_opaque = opaque_scope(entry, &eval_scopes);
        let is_opaque_target = opaque_target(target);
        let unknown_loop = is_for_in && reader.unknown_loop_target(target);
        let uncertain = !(script_var_loop || in_opaque || is_opaque_target || unknown_loop)
            && reader.uncertain_target(target);
        if script_var_loop
            || in_opaque
            || is_opaque_target
            || unknown_loop
            || uncertain
            || reader.target(target)
        {
            let span = reader
                .source
                .span(if is_for_in { target } else { node }, None);
            let mut write = Found::global(span, target);
            write.opaque = (script_var_loop && entry.parent != Some(0))
                || in_opaque
                || is_opaque_target
                || (!script_var_loop && (unknown_loop || uncertain));
            found.push(write);
        }
    }
    found
}

impl<'s, 'tree> Reader<'s, 'tree> {
    fn record_declarations(
        &mut self,
        entries: &[NodeEntry<'tree>],
        id_ident: u16,
        id_shorthand: u16,
        assign_ids: [u16; 3],
    ) {
        for entry in entries {
            let (node, k) = (entry.node, entry.node.kind_id());
            if let Some(decl_idx) = entry
                .decl_target
                .filter(|_| k == id_ident || k == id_shorthand)
            {
                self.declared
                    .entry(self.str_of(node))
                    .or_default()
                    .push(binding(entries, decl_idx));
            }
            let Some(target) = write_target(node, k, assign_ids).map(unwrapped) else {
                continue;
            };
            self.record_reassigned(target, id_ident);
        }
    }

    fn record_reassigned(&mut self, target: Node<'tree>, id_ident: u16) {
        if target.kind_id() == id_ident {
            self.reassigned
                .entry(self.str_of(target))
                .or_default()
                .push(target);
        } else if opaque_target(target) {
            for n in all_nodes(target)
                .into_iter()
                .filter(|n| n.kind_id() == id_ident)
            {
                self.reassigned.entry(self.str_of(n)).or_default().push(n);
            }
        }
    }

    fn str_of(&self, node: Node) -> &'s str {
        node.utf8_text(self.bytes).unwrap_or_default()
    }

    fn binding(&self, node: Node) -> Option<bool> {
        let Some(declarations) = self.declared.get(self.str_of(node)) else {
            return Some(false);
        };
        let mut unknown = false;
        for binding in declarations {
            match binding.scope {
                Some(scope)
                    if scope.start_byte() <= node.start_byte()
                        && node.end_byte() <= scope.end_byte() =>
                {
                    return Some(true);
                }
                Some(_) => {}
                None => unknown = true,
            }
        }
        if unknown {
            None
        } else {
            Some(false)
        }
    }

    fn declared_at(&self, node: Node) -> bool {
        self.binding(node) != Some(false)
    }

    fn uncertain_target(&self, target: Node) -> bool {
        let root = target_root(target);
        if root.kind() != "identifier" {
            return false;
        }
        let binding = self.binding(root);
        if binding.is_none() {
            return true;
        }
        let name = self.str_of(root);
        root.id() != unwrapped(target).id()
            && binding == Some(true)
            && !self
                .declared
                .get(name)
                .is_some_and(|bindings| shown_receiver(bindings, root, self.reassigned.get(name)))
    }

    fn unknown_loop_target(&self, target: Node) -> bool {
        let root = target_root(target);
        root.kind() != "identifier"
            || self.binding(root).is_none()
            || (root.id() != unwrapped(target).id() && self.binding(root) == Some(true))
    }

    /// The target of a reflective write is no free name and no provably fresh local value: a
    /// parameter, a call result, `this`, an import or a member can be the global object
    /// (`write(window)`).
    fn unproven_receiver(&self, target: Node) -> bool {
        let target = unwrapped(target);
        match Node::kind(&target) {
            // A fresh value: the write cannot reach a global.
            "object"
            | "array"
            | "arrow_function"
            | "function_expression"
            | "generator_function"
            | "class" => false,
            "identifier" => {
                if self.binding(target) == Some(false) {
                    return false;
                }
                let name = self.str_of(target);
                !self.declared.get(name).is_some_and(|bindings| {
                    shown_receiver(bindings, target, self.reassigned.get(name))
                })
            }
            _ => true,
        }
    }

    /// A free name of the global object (`window`, `globalThis`, …).
    /// Check node kind before reading UTF-8 text: on deep chains `node` can be a huge
    /// `call_expression`/`member_expression` spanning the whole chain.
    fn window(&self, node: Node) -> bool {
        let node = unwrapped(node);
        Node::kind(&node) == "identifier"
            && node.utf8_text(self.bytes).is_ok_and(is_window_name)
            && !self.declared_at(node)
    }

    /// The name of a member: its property or a literal key; `None` for a run-time key.
    fn member(&self, node: Node) -> Option<&'s str> {
        match Node::kind(&node) {
            "member_expression" => node
                .child_by_field_name("property")
                .and_then(|p| plain(self.str_of(p))),
            _ => node
                .child_by_field_name("index")
                .and_then(|i| self.literal(i)),
        }
    }

    fn literal(&self, node: Node) -> Option<&'s str> {
        if !matches!(Node::kind(&node), "string" | "template_string") {
            return None;
        }
        let text = self.str_of(node);
        let quoted = !named_children(node)
            .iter()
            .any(|c| Node::kind(c) == "template_substitution");
        quoted
            .then(|| plain(text.get(1..text.len().saturating_sub(1))?))
            .flatten()
    }

    /// A target that can replace a global, including a computed member name.
    fn target(&self, target: Node) -> bool {
        let target = unwrapped(target);
        if Node::kind(&target) == "identifier" {
            return !self.declared_at(target);
        }
        // The chain from the target down to its root object.
        let mut chain = vec![target];
        while let Some(object) = chain
            .last()
            .filter(|at| matches!(Node::kind(at), "member_expression" | "subscript_expression"))
            .and_then(|at| at.child_by_field_name("object"))
        {
            Vec::push(&mut chain, unwrapped(object));
        }
        let Some(&root) = chain.last() else {
            return false;
        };
        let accessors = &chain[..Vec::len(&chain) - 1];
        if self.window(root) {
            // `window.self.open = f` writes `open`: skip the window names after the root.
            return accessors
                .iter()
                .any(|at| self.member(*at).is_none_or(|name| !is_window_name(name)));
        }
        // A member patch of another global (`Math.max = f`, #1674): a call of the member runs the
        // value. A literal value can be no function.
        self.free(root)
    }

    fn free(&self, node: Node) -> bool {
        Node::kind(&node) == "identifier" && !self.declared_at(node)
    }

    fn window_chain(&self, mut node: Node) -> bool {
        while !self.window(node) {
            let Some(inner) = matches!(
                Node::kind(&node),
                "member_expression" | "subscript_expression"
            )
            .then(|| node.child_by_field_name("object"))
            .flatten()
            .map(unwrapped) else {
                return false;
            };
            if !self.member(node).is_some_and(is_window_name) {
                return false;
            }
            node = inner;
        }
        true
    }

    /// The `Object` or `Reflect` owner of a reflective call, either bare or through a window chain
    /// (`window.Object`, `globalThis.Reflect`).
    fn reflective_owner(&self, object: Node) -> Option<&'s str> {
        if self.window(object) {
            return None;
        }
        if Node::kind(&object) == "identifier" {
            return Some(self.str_of(object));
        }
        object
            .child_by_field_name("object")
            .map(unwrapped)
            .filter(|root| self.window_chain(*root))
            .and_then(|_| self.member(object))
    }

    /// A reflective write (`Object.assign`, `Reflect.set`, `Object.defineProperty`, …) or
    /// `__defineGetter__`/`__defineSetter__`. Emits a runtime window for any free or unproven
    /// receiver; only a provably fresh local receiver is exempt.
    fn reflective_call(&self, call: Node) -> Option<(Found, bool)> {
        let callee = call.child_by_field_name("function").map(unwrapped)?;
        if Node::kind(&callee) == "identifier" {
            return None;
        }
        let method = self.member(callee)?;
        let is_getter = matches!(method, "__defineGetter__" | "__defineSetter__");
        if !is_getter && !REFLECTIVE.iter().any(|(_, m)| *m == method) {
            return None;
        }
        let object = callee.child_by_field_name("object").map(unwrapped)?;
        if is_getter {
            let span = self.source.span(call, None);
            // `window.__defineGetter__('x', g)` writes `x`; `console.__defineGetter__('log', g)`
            // patches `console` (#1674); any unproven receiver can be a global.
            if self.free(object) {
                return Some((Found::global(span, object), false));
            }
            let uncertain = self.uncertain_target(object) || self.unproven_receiver(object);
            return uncertain.then(|| (Found::global(span, call), true));
        }
        let owner = self.reflective_owner(object)?;
        if !REFLECTIVE.contains(&(owner, method)) {
            return None;
        }
        let span = self.source.span(call, None);
        let arguments: Vec<Node> = call
            .child_by_field_name("arguments")
            .map(named_children)
            .unwrap_or_default()
            .into_iter()
            .filter(|a| Node::kind(a) != "comment")
            .collect();
        let owner_uncertain = self.uncertain_target(object)
            || (Node::kind(&object) == "identifier" && self.unproven_receiver(object));
        let owner_declared = Node::kind(&object) == "identifier" && self.declared_at(object);
        let target = arguments.first().copied().map(unwrapped);
        let target_uncertain = target
            .is_some_and(|target| self.uncertain_target(target) || self.unproven_receiver(target));
        if owner_uncertain || target_uncertain {
            return Some((Found::global(span, call), true));
        }
        let target = target.filter(|target| !owner_declared && self.free(*target))?;
        let writes_members = !matches!(method, "assign" | "defineProperties")
            || arguments
                .iter()
                .skip(1)
                .copied()
                .map(unwrapped)
                .any(|source| {
                    source.kind() != "object"
                        || named_children(source)
                            .iter()
                            .any(|part| part.kind() != "comment")
                });
        writes_members.then(|| (Found::global(span, target), false))
    }

    /// The top-level bindings of a classic script: each one is a global of the page.
    fn script_bindings(&self, root: Node) -> Vec<Found> {
        let mut found = Vec::new();
        for top in named_children(root) {
            match Node::kind(&top) {
                "lexical_declaration" | "variable_declaration" => {
                    found.extend(
                        named_children(top)
                            .into_iter()
                            .filter(|d| Node::kind(d) == "variable_declarator")
                            .map(|d| Found::global(self.source.span(d, None), d)),
                    );
                }
                "function_declaration"
                | "generator_function_declaration"
                | "class_declaration"
                | "enum_declaration"
                | "internal_module"
                    if top.child_by_field_name("name").is_some() =>
                {
                    found.push(Found::global(self.source.span(top, None), top));
                }
                _ => {}
            }
        }
        found
    }
}

/// A name without escapes; a name with an escape is one that the reader does not read.
fn plain(text: &str) -> Option<&str> {
    (!text.contains('\\')).then_some(text)
}

#[cfg(test)]
#[path = "outside_reflective_tests.rs"]
mod reflective_tests;
