// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written calls that can execute code outside the scanned syntax.

use tree_sitter::Node;

use crate::outside_names::{binding_scope, named_children, unwrapped, NodeEntry};

pub(crate) fn calls(entries: &[NodeEntry<'_>], bytes: &[u8]) -> Vec<(usize, bool)> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let node = entry.node;
            let callee = match node.kind() {
                "call_expression" => node.child_by_field_name("function"),
                "new_expression" => node.child_by_field_name("constructor"),
                _ => None,
            }
            .map(unwrapped)?;
            // Check node kind before reading text: on deep chains `callee` is a `member_expression`
            // spanning up to the whole chain, so reading its text unconditionally is O(N^2).
            let callee_kind = callee.kind();
            if callee_kind == "identifier"
                && node.kind() == "call_expression"
                && callee.utf8_text(bytes) == Ok("eval")
            {
                return Some((idx, true));
            }
            let global_name = global_callee(callee, bytes);
            let dynamic = if global_name == Some("Function") {
                true
            } else if matches!(global_name, Some("setTimeout" | "setInterval")) {
                argument(node).is_some_and(|arg| !function_value(arg, entries, bytes))
            } else if callee_kind == "member_expression" {
                document_write(callee, bytes)
            } else {
                false
            };
            dynamic.then_some((idx, false))
        })
        .collect()
}

fn global_callee<'a>(callee: Node<'_>, bytes: &'a [u8]) -> Option<&'a str> {
    if callee.kind() == "identifier" {
        return callee.utf8_text(bytes).ok();
    }
    if callee.kind() != "member_expression" {
        return None;
    }
    let owner = callee.child_by_field_name("object").map(unwrapped)?;
    if owner.kind() != "identifier"
        || !matches!(owner.utf8_text(bytes), Ok("window" | "globalThis" | "self"))
    {
        return None;
    }
    callee
        .child_by_field_name("property")?
        .utf8_text(bytes)
        .ok()
}

fn argument(node: Node) -> Option<Node> {
    node.child_by_field_name("arguments")
        .and_then(|args| {
            named_children(args)
                .into_iter()
                .find(|arg| arg.kind() != "comment")
        })
        .map(unwrapped)
}

fn function_value(arg: Node, entries: &[NodeEntry], bytes: &[u8]) -> bool {
    if matches!(
        arg.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    ) {
        return true;
    }
    if arg.kind() != "identifier" {
        return false;
    }
    let Ok(name) = arg.utf8_text(bytes) else {
        return false;
    };
    if entries.iter().any(|entry| {
        let node = entry.node;
        let target = match node.kind() {
            "assignment_expression" | "augmented_assignment_expression" => {
                node.child_by_field_name("left")
            }
            "update_expression" => node.child_by_field_name("argument"),
            _ => None,
        }
        .map(unwrapped);
        target.is_some_and(|target| {
            target.kind() == "identifier" && target.utf8_text(bytes) == Ok(name)
        })
    }) {
        return false;
    }
    let mut matched = false;
    for candidate in entries.iter().filter(|entry| {
        entry.node.kind() == "identifier" && entry.node.utf8_text(bytes) == Ok(name)
    }) {
        let Some(decl_idx) = candidate.decl_target else {
            continue;
        };
        let Some(decl_entry) = entries.get(decl_idx) else {
            continue;
        };
        let decl = decl_entry.node;
        let scope = if decl.kind() == "function_declaration" {
            decl_entry
                .parent
                .and_then(|idx| entries.get(idx))
                .map(|entry| entry.node)
                .filter(|parent| matches!(parent.kind(), "program" | "statement_block"))
        } else {
            binding_scope(entries, decl_idx)
        };
        let Some(scope) = scope else { return false };
        if scope.start_byte() <= arg.start_byte() && arg.end_byte() <= scope.end_byte() {
            let function = decl.kind() == "function_declaration"
                || (decl.kind() == "variable_declarator"
                    && decl
                        .child_by_field_name("value")
                        .map(unwrapped)
                        .is_some_and(|value| {
                            matches!(
                                value.kind(),
                                "arrow_function" | "function_expression" | "generator_function"
                            )
                        }));
            if matched || !function {
                return false;
            }
            matched = true;
        }
    }
    matched
}

fn document_write(callee: Node, bytes: &[u8]) -> bool {
    let Some(owner) = callee.child_by_field_name("object").map(unwrapped) else {
        return false;
    };
    let Some(property) = callee.child_by_field_name("property") else {
        return false;
    };
    owner.kind() == "identifier"
        && owner.utf8_text(bytes) == Ok("document")
        && matches!(property.utf8_text(bytes), Ok("write" | "writeln"))
}
