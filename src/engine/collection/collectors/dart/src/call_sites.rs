// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written call sites of one Dart source (AD-2883): calls, cascade calls and instance
//! creations, with the called name and the enclosing function or method. The tree gives no
//! target: a call site is an observation, never a resolved call.

use tree_sitter::Node;

use crate::syntax::CallSite;
use crate::tree::{walk, Source};

/// Each written call of the tree, in document order.
pub(crate) fn call_sites(root: Node<'_>, source: &Source<'_>) -> Vec<CallSite> {
    walk(root)
        .filter_map(|node| {
            let (end, name) = match node.kind() {
                "call_expression" | "cascade_call_expression" => {
                    let callee = node
                        .child_by_field_name("function")
                        .or_else(|| node.child_by_field_name("property"))?;
                    let end = node.child_by_field_name("type_arguments").unwrap_or(callee);
                    (end, called_name(callee).unwrap_or(callee))
                }
                "new_expression" | "const_object_expression" | "constructor_invocation" => {
                    constructor(node)?
                }
                _ => return None,
            };
            let start = if node.kind() == "cascade_call_expression" {
                std::iter::successors(node.parent(), |parent| parent.parent())
                    .find(|parent| parent.kind() == "cascade_section")?
                    .start_byte()
            } else {
                node.start_byte()
            };
            Some(CallSite {
                expression: expression(source, start, end.end_byte()),
                site: source.span(name),
                scope: scope(node, source),
            })
        })
        .collect()
}

fn constructor(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if let Some(selector) = node.child_by_field_name("constructor") {
        return Some((selector, selector));
    }
    // The grammar leaves the `new` token of `A.new()` outside the constructor field.
    if node.kind() == "constructor_invocation" {
        let selector = node
            .children(&mut node.walk())
            .find(|child| child.kind() == "new")?;
        return Some((selector, selector));
    }
    let created = node.child_by_field_name("type")?;
    let last = created
        .named_children(&mut created.walk())
        .filter(|child| child.kind() == "type_identifier")
        .last();
    Some((created, last.unwrap_or(created)))
}

// Chained calls share receiver prefixes. Keep the called end without copying the whole chain.
fn expression(source: &Source<'_>, start: usize, end: usize) -> String {
    const LIMIT: usize = 400;
    if end.saturating_sub(start) <= LIMIT {
        return source.decode(start, end);
    }
    let mut from = end.saturating_sub(LIMIT - '…'.len_utf8());
    while source
        .data
        .get(from)
        .is_some_and(|byte| byte & 0xc0 == 0x80)
    {
        from += 1;
    }
    format!("…{}", source.decode(from, end))
}

/// The name that a callee calls: `g` in `g`, `b` in `a.b` or `a?.b`, `g` in `g<int>`.
fn called_name(callee: Node<'_>) -> Option<Node<'_>> {
    match callee.kind() {
        "identifier" => Some(callee),
        "member_expression"
        | "null_aware_member_expression"
        | "cascade_member_expression"
        | "cascade_null_aware_member_expression" => callee.child_by_field_name("property"),
        "instantiation_expression" => called_name(callee.child_by_field_name("function")?),
        _ => None,
    }
}

/// The names of the innermost top-level function, or of the class-like and its method, that
/// holds `node`. A getter, setter, operator or constructor is no method here: its calls belong to
/// the enclosing scope.
fn scope(node: Node<'_>, source: &Source<'_>) -> Vec<String> {
    let mut current = node;
    while let Some(parent) = current.parent() {
        current = parent;
        let name_of = |holder: Node<'_>| {
            let signature = holder.child_by_field_name("signature")?;
            let function = match signature.kind() {
                "function_signature" => signature,
                _ => signature
                    .named_child(0)
                    .filter(|n| n.kind() == "function_signature")?,
            };
            Some(source.text(function.child_by_field_name("name")?))
        };
        match current.kind() {
            "function_declaration" => return name_of(current).into_iter().collect(),
            "method_declaration" => {
                let Some(method) = name_of(current) else {
                    continue;
                };
                // member_declaration → body → class-like
                let owner = current
                    .parent()
                    .and_then(|member| member.parent())
                    .and_then(|body| body.parent())
                    .and_then(|owner| owner.child_by_field_name("name"));
                return match owner {
                    Some(owner) => vec![source.text(owner), method],
                    None => Vec::new(),
                };
            }
            _ => {}
        }
    }
    Vec::new()
}

#[cfg(test)]
#[path = "../tests/unit/call_sites_tests.rs"]
mod tests;
