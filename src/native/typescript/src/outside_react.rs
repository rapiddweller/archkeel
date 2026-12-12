// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Strictly local React `useRef` container proof for TypeScript outside forms.
//!
//! Only `const r = useRef(...)` (or `React.useRef(...)`) whose `useRef`/`React` binding comes
//! directly and unshadowed from `"react"`, and whose write targets only `r.current`, is proven
//! local. Any deeper property (`r.current.x = ...`), computed key (`r[k] = ...`), reflective
//! write, shadowing, or reassignment stays an opaque runtime window.

use std::collections::HashMap;

use tree_sitter::Node;

use crate::outside_names::{named_children, unwrapped, Binding, ReceiverProof};

pub(crate) fn mark_react_ref_boxes<'s, 'tree>(
    root: Node<'tree>,
    bytes: &'s [u8],
    declared: &mut HashMap<&'s str, Vec<Binding<'tree>>>,
    reassigned: &HashMap<&'s str, Vec<Node<'tree>>>,
) {
    let (use_ref_names, react_ns_names) = react_ref_imports(root, bytes, declared, reassigned);
    if use_ref_names.is_empty() && react_ns_names.is_empty() {
        return;
    }
    for bindings in declared.values_mut() {
        for binding in bindings {
            if binding.proof == ReceiverProof::None
                && binding.initializer.is_some_and(|init| {
                    is_react_use_ref_call(init, &use_ref_names, &react_ns_names, bytes)
                })
            {
                binding.proof = ReceiverProof::ReactRefBox;
            }
        }
    }
}

pub(crate) fn is_direct_current_member(target: Node, root: Node, bytes: &[u8]) -> bool {
    target.kind() == "member_expression"
        && target
            .child_by_field_name("object")
            .map(unwrapped)
            .is_some_and(|obj| obj.id() == root.id())
        && target
            .child_by_field_name("property")
            .and_then(|prop| prop.utf8_text(bytes).ok())
            == Some("current")
}

fn react_ref_imports<'s, 'tree>(
    root: Node<'tree>,
    bytes: &'s [u8],
    declared: &HashMap<&'s str, Vec<Binding<'tree>>>,
    reassigned: &HashMap<&'s str, Vec<Node<'tree>>>,
) -> (Vec<&'s str>, Vec<&'s str>) {
    let mut use_ref_names = Vec::new();
    let mut react_ns_names = Vec::new();
    let text = |n: Node| n.utf8_text(bytes).unwrap_or_default();
    let unshadowed = |name: &'s str| {
        declared.get(name).is_some_and(|b| b.len() == 1) && !reassigned.contains_key(name)
    };
    for top in named_children(root) {
        if top.kind() != "import_statement" {
            continue;
        }
        let Some(src) = top.child_by_field_name("source") else {
            continue;
        };
        let raw = text(src);
        if raw.get(1..raw.len().saturating_sub(1)) != Some("react") {
            continue;
        }
        for clause in named_children(top) {
            if clause.kind() == "import_clause" {
                collect_react_clause(
                    clause,
                    bytes,
                    &unshadowed,
                    &mut use_ref_names,
                    &mut react_ns_names,
                );
            }
        }
    }
    (use_ref_names, react_ns_names)
}

fn collect_react_clause<'s>(
    clause: Node<'_>,
    bytes: &'s [u8],
    unshadowed: &impl Fn(&'s str) -> bool,
    use_ref_names: &mut Vec<&'s str>,
    react_ns_names: &mut Vec<&'s str>,
) {
    let text = |n: Node| n.utf8_text(bytes).unwrap_or_default();
    for child in named_children(clause) {
        match child.kind() {
            "identifier" if unshadowed(text(child)) => react_ns_names.push(text(child)),
            "namespace_import" => {
                react_ns_names.extend(
                    named_children(child)
                        .into_iter()
                        .filter(|id_node| id_node.kind() == "identifier")
                        .map(text)
                        .filter(|name| unshadowed(name)),
                );
            }
            "named_imports" => {
                collect_named_use_ref(child, bytes, unshadowed, use_ref_names);
            }
            _ => {}
        }
    }
}

fn collect_named_use_ref<'s>(
    named_imports: Node<'_>,
    bytes: &'s [u8],
    unshadowed: &impl Fn(&'s str) -> bool,
    use_ref_names: &mut Vec<&'s str>,
) {
    let text = |n: Node| n.utf8_text(bytes).unwrap_or_default();
    for spec in named_children(named_imports) {
        if spec.kind() != "import_specifier" {
            continue;
        }
        let Some(orig) = spec.child_by_field_name("name") else {
            continue;
        };
        if text(orig) != "useRef" {
            continue;
        }
        let local = text(spec.child_by_field_name("alias").unwrap_or(orig));
        if unshadowed(local) {
            use_ref_names.push(local);
        }
    }
}

fn is_react_use_ref_call(
    init: Node,
    use_ref_names: &[&str],
    react_ns_names: &[&str],
    bytes: &[u8],
) -> bool {
    if init.kind() != "call_expression" {
        return false;
    }
    let Some(callee) = init.child_by_field_name("function").map(unwrapped) else {
        return false;
    };
    let text = |n: Node| n.utf8_text(bytes).unwrap_or_default();
    match callee.kind() {
        "identifier" => use_ref_names.contains(&text(callee)),
        "member_expression" => {
            let Some(obj) = callee.child_by_field_name("object").map(unwrapped) else {
                return false;
            };
            let Some(prop) = callee.child_by_field_name("property") else {
                return false;
            };
            obj.kind() == "identifier"
                && react_ns_names.contains(&text(obj))
                && text(prop) == "useRef"
        }
        _ => false,
    }
}
