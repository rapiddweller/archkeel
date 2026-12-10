// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The writes that replace a global in one program outside the scan roots (#1546). The reader is syntactic and local to the program: it needs no scope facts of
//! the scan, because the file is no module of the scan.

use std::collections::HashMap;

use tree_sitter::Node;

use crate::outside_names::{
    all_nodes, binding, collect_tree, named_children, opaque_scope, shown_receiver, target_root,
    unwrapped, Binding, NodeEntry,
};
use crate::source::{Source, Span};
use crate::source_input::is_window_name;

#[path = "outside_sites.rs"]
mod sites;
pub(crate) use sites::{global_accesses, runtime_site, runtime_sites};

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
    source: Source<'s>,
    bytes: &'s [u8],
    declared: HashMap<String, Vec<Binding<'tree>>>,
    reassigned: HashMap<String, Vec<Node<'tree>>>,
}

/// Writes that replace a global, with module scope selected by syntax or the page.
pub(crate) fn writes_of(root: Node, bytes: &[u8], module: bool) -> Vec<Found> {
    let mut reader = Reader {
        source: Source::new(bytes),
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
    reader.record_declarations(&entries);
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
            .any(|top| top_level_module(*top));
    if !module {
        found.extend(reader.script_bindings(root));
    }
    for entry in &entries {
        let node = entry.node;
        let script_var_loop = !module
            && node.kind() == "for_in_statement"
            && node
                .child_by_field_name("kind")
                .is_some_and(|kind| kind.kind() == "var")
            && entry
                .exec_scope
                .is_some_and(|scope| entries[scope].node.kind() == "program");
        let target = match Node::kind(&node) {
            "assignment_expression" | "augmented_assignment_expression" => {
                node.child_by_field_name("left")
            }
            "update_expression" => node.child_by_field_name("argument"),
            "for_in_statement" if script_var_loop || node.child_by_field_name("kind").is_none() => {
                node.child_by_field_name("left")
            }
            "call_expression" => {
                if let Some((mut write, uncertain)) = reader.reflective_call(node) {
                    write.opaque = uncertain || opaque_scope(entry, &eval_scopes);
                    found.push(write);
                }
                None
            }
            _ => None,
        };
        if let Some(target) = target.filter(|target| {
            script_var_loop
                || opaque_scope(entry, &eval_scopes)
                || opaque_target(*target)
                || (node.kind() == "for_in_statement" && reader.unknown_loop_target(*target))
                || reader.uncertain_target(*target)
                || reader.target(*target)
        }) {
            let span = reader.source.span(
                if node.kind() == "for_in_statement" {
                    target
                } else {
                    node
                },
                None,
            );
            let mut write = Found::global(span, target);
            write.opaque = (script_var_loop && entry.parent != Some(0))
                || opaque_scope(entry, &eval_scopes)
                || opaque_target(target)
                || (!script_var_loop
                    && (node.kind() == "for_in_statement" && reader.unknown_loop_target(target)
                        || reader.uncertain_target(target)));
            Vec::push(&mut found, write);
        }
    }
    found
}

fn opaque_target(target: Node) -> bool {
    matches!(unwrapped(target).kind(), "object_pattern" | "array_pattern")
}

/// A top-level `import` or `export` makes a program a module.
fn top_level_module(node: Node) -> bool {
    matches!(Node::kind(&node), "import_statement" | "export_statement")
}

impl<'tree> Reader<'_, 'tree> {
    fn record_declarations(&mut self, entries: &[NodeEntry<'tree>]) {
        for entry in entries {
            let node = entry.node;
            let declared_decl = matches!(
                node.kind(),
                "identifier" | "shorthand_property_identifier_pattern"
            )
            .then_some(entry.decl_target)
            .flatten();
            if let Some(decl_idx) = declared_decl {
                let name = self.text(node);
                self.declared
                    .entry(name)
                    .or_default()
                    .push(binding(entries, decl_idx));
            }
            let target = match node.kind() {
                "assignment_expression" | "augmented_assignment_expression" => {
                    node.child_by_field_name("left")
                }
                "update_expression" => node.child_by_field_name("argument"),
                _ => None,
            }
            .map(unwrapped);
            let names = target
                .filter(|target| target.kind() == "identifier" || opaque_target(*target))
                .map(all_nodes)
                .unwrap_or_default();
            for name in names.into_iter().filter(|node| node.kind() == "identifier") {
                self.reassigned
                    .entry(self.text(name))
                    .or_default()
                    .push(name);
            }
        }
    }

    fn text(&self, node: Node) -> String {
        node.utf8_text(self.bytes).unwrap_or_default().to_owned()
    }

    fn binding(&self, node: Node) -> Option<bool> {
        let Some(declarations) = self.declared.get(&self.text(node)) else {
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
        if self.binding(root).is_none() {
            return true;
        }
        root.id() != unwrapped(target).id()
            && self.binding(root) == Some(true)
            && !self.declared.get(&self.text(root)).is_some_and(|bindings| {
                shown_receiver(bindings, root, self.reassigned.get(&self.text(root)))
            })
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
                let name = self.text(target);
                !self.declared.get(&name).is_some_and(|bindings| {
                    shown_receiver(bindings, target, self.reassigned.get(&name))
                })
            }
            _ => true,
        }
    }

    /// A free name of the global object (`window`, `globalThis`, …).
    fn window(&self, node: Node) -> bool {
        let node = unwrapped(node);
        let name = Reader::text(self, node);
        Node::kind(&node) == "identifier" && is_window_name(&name) && !self.declared_at(node)
    }

    /// The name of a member: its property or a literal key; `None` for a run-time key.
    fn member(&self, node: Node) -> Option<String> {
        match Node::kind(&node) {
            "member_expression" => node
                .child_by_field_name("property")
                .and_then(|p| plain(&Reader::text(self, p))),
            _ => node
                .child_by_field_name("index")
                .and_then(|i| self.literal(i)),
        }
    }

    fn literal(&self, node: Node) -> Option<String> {
        let text = Reader::text(self, node);
        let quoted = matches!(Node::kind(&node), "string" | "template_string")
            && !named_children(node)
                .iter()
                .any(|c| Node::kind(c) == "template_substitution");
        quoted
            .then(|| plain(text.get(1..str::len(&text).saturating_sub(1))?))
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
                .any(|at| self.member(*at).is_none_or(|name| !is_window_name(&name)));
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
            if !self.member(node).is_some_and(|name| is_window_name(&name)) {
                return false;
            }
            node = inner;
        }
        true
    }

    /// The `Object` or `Reflect` owner of a reflective call, either bare or through a window chain
    /// (`window.Object`, `globalThis.Reflect`).
    fn reflective_owner(&self, object: Node) -> Option<String> {
        if self.window(object) {
            return None;
        }
        if Node::kind(&object) == "identifier" {
            return Some(Reader::text(self, object));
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
        let method = self
            .member(callee)
            .filter(|_| Node::kind(&callee) != "identifier")?;
        let object = callee.child_by_field_name("object").map(unwrapped)?;
        let span = self.source.span(call, None);
        if matches!(
            String::as_str(&method),
            "__defineGetter__" | "__defineSetter__"
        ) {
            // `window.__defineGetter__('x', g)` writes `x`; `console.__defineGetter__('log', g)`
            // patches `console` (#1674); any unproven receiver can be a global.
            if self.free(object) {
                return Some((Found::global(span, object), false));
            }
            let uncertain = self.uncertain_target(object) || self.unproven_receiver(object);
            return uncertain.then(|| (Found::global(span, call), true));
        }
        let owner = self.reflective_owner(object)?;
        if !REFLECTIVE.contains(&(owner.as_str(), method.as_str())) {
            return None;
        }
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
        let writes_members = !matches!(method.as_str(), "assign" | "defineProperties")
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
            let operations: Vec<Node> = match Node::kind(&top) {
                "lexical_declaration" | "variable_declaration" => named_children(top)
                    .into_iter()
                    .filter(|d| Node::kind(d) == "variable_declarator")
                    .collect(),
                "function_declaration"
                | "generator_function_declaration"
                | "class_declaration"
                | "enum_declaration"
                | "internal_module"
                    if top.child_by_field_name("name").is_some() =>
                {
                    vec![top]
                }
                _ => Vec::new(),
            };
            for operation in operations {
                Vec::push(
                    &mut found,
                    Found::global(self.source.span(operation, None), operation),
                );
            }
        }
        found
    }
}

/// A name without escapes; a name with an escape is one that the reader does not read.
fn plain(text: &str) -> Option<String> {
    (!text.contains('\\')).then(|| text.to_owned())
}

#[cfg(test)]
#[path = "outside_reflective_tests.rs"]
mod reflective_tests;
