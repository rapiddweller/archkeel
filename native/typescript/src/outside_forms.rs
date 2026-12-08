// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The writes that replace a global in one program outside the scan roots (#1546). The reader is syntactic and local to the program: it needs no scope facts of
//! the scan, because the file is no module of the scan.

use std::collections::HashMap;

use archkeel_facts::data::{OperationAnchor, RuntimeSite};
use tree_sitter::Node;

use crate::outside_names::{
    all_nodes, binding, declaration, execution_scope, named_children, opaque_scope, shown_receiver,
    target_root, unwrapped, Binding,
};
use crate::source::{Source, Span};
use crate::source_input::is_window_name;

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
    let nodes = all_nodes(root);
    let calls = crate::outside_dynamic::calls(&nodes, bytes);
    let eval_calls: Vec<_> = calls
        .iter()
        .filter_map(|(node, eval)| eval.then_some(*node))
        .collect();
    let eval_scopes: Vec<_> = eval_calls
        .iter()
        .filter_map(|node| execution_scope(*node))
        .collect();
    reader.record_declarations(&nodes);
    let mut found = Vec::new();
    for (node, _) in calls {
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
    for node in nodes {
        let script_var_loop = !module
            && node.kind() == "for_in_statement"
            && node
                .child_by_field_name("kind")
                .is_some_and(|kind| kind.kind() == "var")
            && execution_scope(node).is_some_and(|scope| scope.kind() == "program");
        let target = match Node::kind(&node) {
            "assignment_expression" | "augmented_assignment_expression" => {
                node.child_by_field_name("left")
            }
            "update_expression" => node.child_by_field_name("argument"),
            "for_in_statement" if script_var_loop || node.child_by_field_name("kind").is_none() => {
                node.child_by_field_name("left")
            }
            "call_expression" => {
                let uncertain = reader.uncertain_reflective(node);
                let write = reader.reflective(node).or_else(|| {
                    uncertain.then(|| Found::global(reader.source.span(node, None), node))
                });
                if let Some(mut write) = write {
                    write.opaque = uncertain || opaque_scope(node, &eval_scopes);
                    found.push(write);
                }
                None
            }
            _ => None,
        };
        if let Some(target) = target.filter(|target| {
            script_var_loop
                || opaque_scope(node, &eval_scopes)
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
            write.opaque = (script_var_loop && node.parent() != Some(root))
                || opaque_scope(node, &eval_scopes)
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

/// Global-object references whose effect the collector does not resolve.
pub(crate) fn global_accesses(
    root: Node,
    bytes: &[u8],
    covered: impl Fn(&Node) -> bool,
) -> Vec<Span> {
    let source = Source::new(bytes);
    all_nodes(root)
        .into_iter()
        .filter(|node| {
            node.kind() == "identifier"
                && matches!(
                    node.utf8_text(bytes),
                    Ok("globalThis" | "window" | "self" | "global")
                )
                && !covered(node)
        })
        .map(|node| source.span(node, None))
        .collect()
}

pub(crate) fn runtime_site(
    root: Node,
    span: &Span,
    bytes: &[u8],
    path: &str,
) -> Option<RuntimeSite> {
    let expression = std::str::from_utf8(bytes.get(span.bytes.clone())?)
        .ok()?
        .trim();
    let item = enclosing_item(root, span, bytes)?;
    let anchor = OperationAnchor::of(&item, expression)?;
    RuntimeSite::exact(path, "", anchor, expression)
}

fn enclosing_item(root: Node, span: &Span, bytes: &[u8]) -> Option<String> {
    let node = root.descendant_for_byte_range(span.bytes.start, span.bytes.end)?;
    let mut items = Vec::new();
    let mut parent = Some(node);
    while let Some(node) = parent {
        parent = node.parent();
        let kind = node.kind();
        if matches!(
            kind,
            "class_declaration"
                | "class"
                | "function_declaration"
                | "function_expression"
                | "generator_function"
                | "generator_function_declaration"
                | "method_definition"
                | "arrow_function"
                | "internal_module"
        ) {
            let name = node.child_by_field_name("name").or_else(|| {
                parent
                    .filter(|node| matches!(node.kind(), "variable_declarator"))
                    .and_then(|node| node.child_by_field_name("name"))
            });
            let name = name
                .and_then(|node| node.utf8_text(bytes).ok())
                .unwrap_or("");
            items.push((kind, name));
        }
    }
    items.reverse();
    serde_json::to_string(&items).ok()
}

/// A top-level `import` or `export` makes a program a module.
fn top_level_module(node: Node) -> bool {
    matches!(Node::kind(&node), "import_statement" | "export_statement")
}

impl<'tree> Reader<'_, 'tree> {
    fn record_declarations(&mut self, nodes: &[Node<'tree>]) {
        for node in nodes {
            let declared_name = matches!(
                Node::kind(node),
                "identifier" | "shorthand_property_identifier_pattern"
            )
            .then(|| declaration(*node))
            .flatten();
            if let Some(decl) = declared_name {
                let name = self.text(*node);
                self.declared.entry(name).or_default().push(binding(decl));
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

    fn uncertain_reflective(&self, call: Node) -> bool {
        let Some(callee) = call.child_by_field_name("function").map(unwrapped) else {
            return false;
        };
        let Some(owner) = callee.child_by_field_name("object").map(unwrapped) else {
            return false;
        };
        let Some(method) = self.member(callee) else {
            return false;
        };
        if !REFLECTIVE.contains(&(self.text(owner).as_str(), method.as_str())) {
            return false;
        }
        let argument = call.child_by_field_name("arguments").and_then(|arguments| {
            named_children(arguments)
                .into_iter()
                .find(|argument| argument.kind() != "comment")
        });
        self.uncertain_target(owner)
            || argument.is_some_and(|argument| {
                self.uncertain_target(argument) || self.unproven_receiver(argument)
            })
    }

    /// The target of a reflective write is no free name (`reflective` reads those) and no provably local
    /// value: a parameter, a call result, `this` or a member can be the global object (`write(window)`).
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
                let name = self.text(target);
                self.declared.get(&name).is_some_and(|bindings| {
                    !shown_receiver(bindings, target, self.reassigned.get(&name))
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

    /// A reflective write on a window name: `Object.defineProperty(window, 'x', …)` and the other
    /// members of `REFLECTIVE`, and `window.__defineGetter__('x', …)`.
    fn reflective(&self, call: Node) -> Option<Found> {
        let span = || self.source.span(call, None);
        let callee = call.child_by_field_name("function").map(unwrapped)?;
        let arguments: Vec<Node> = call
            .child_by_field_name("arguments")
            .map(named_children)
            .unwrap_or_default()
            .into_iter()
            .filter(|a| Node::kind(a) != "comment")
            .collect();
        let method = self
            .member(callee)
            .filter(|_| Node::kind(&callee) != "identifier")?;
        let object = callee.child_by_field_name("object").map(unwrapped)?;
        if matches!(
            String::as_str(&method),
            "__defineGetter__" | "__defineSetter__"
        ) {
            // `window.__defineGetter__('x', g)` writes `x`; `console.__defineGetter__('log', g)`
            // patches `console` (#1674).
            return self.free(object).then(|| Found::global(span(), object));
        }
        let owner = if self.window(object) {
            None
        } else if Node::kind(&object) == "identifier" && !self.declared_at(object) {
            Some(Reader::text(self, object))
        } else {
            object
                .child_by_field_name("object")
                .filter(|root| self.window(*root))
                .and_then(|_| self.member(object))
        };
        let reflective = owner
            .as_deref()
            .is_some_and(|owner| REFLECTIVE.contains(&(owner, String::as_str(&method))));
        let target = arguments
            .first()
            .copied()
            .filter(|target| self.free(unwrapped(*target)))?;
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
        (reflective && writes_members).then(|| Found::global(span(), target))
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
