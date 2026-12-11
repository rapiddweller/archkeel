// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a file does that no static import can prove: loaders, indirect `require`, comments.
//!
//! Each concern becomes a collection gap, so the file never reads as proven (`parse.parse`).

use std::collections::HashMap;

use tree_sitter::Node;

use crate::jsdoc;
use crate::references::{literal, Form, Reference};
use crate::scan::Scan;
use crate::source::{Source, Span};
use crate::source_input::{classify_specifier, Reach, SourceKind, Suffix};

const LOADER: &str = "Node module loader is not observed";

pub(crate) struct Concern {
    pub reason: String,
    pub span: Span,
}

/// What `require_concerns` finds, with whether a name `require` may be rebound.
pub(crate) struct Found {
    pub list: Vec<Concern>,
    pub shadows_require: bool,
}

fn contains(data: &[u8], needle: &[u8]) -> bool {
    data.windows(needle.len()).any(|window| window == needle)
}

fn starts_with(parent: Option<Node>, node: Node, kinds: &[&str]) -> bool {
    parent.is_some_and(|parent| {
        kinds.contains(&parent.kind()) && parent.start_byte() == node.start_byte()
    })
}

fn concern(source: &Source, node: Node, reason: &str) -> Concern {
    Concern {
        reason: reason.to_owned(),
        span: source.span(node, None),
    }
}

/// Map each target node id to its immediate parent in one iterative AST walk.
/// WHY: tree-sitter's `Node::parent()` descends from root on every call, turning deep chains of
/// `require` references into `O(depth^2)` work.
fn require_parents<'t>(root: Node<'t>, nodes: &[Node<'t>]) -> HashMap<usize, Option<Node<'t>>> {
    let mut parents: HashMap<usize, Option<Option<Node<'t>>>> = HashMap::new();
    for node in nodes {
        parents.insert(node.id(), None);
    }
    let mut remaining = parents.len();
    if remaining == 0 {
        return HashMap::new();
    }
    let mut cursor = root.walk();
    let mut stack: Vec<Node<'t>> = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            // `require_names` only holds 7-byte `require` nodes; filter by length before hashing.
            let matched = node.end_byte().saturating_sub(node.start_byte()) == 7
                && record_parent(&mut parents, node, &stack);
            remaining -= usize::from(matched);
            if remaining == 0 {
                break;
            }
            if cursor.goto_first_child() {
                stack.push(node);
                continue;
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return finalize_parents(parents);
            }
            stack.pop();
        }
    }
    finalize_parents(parents)
}

fn record_parent<'t>(
    parents: &mut HashMap<usize, Option<Option<Node<'t>>>>,
    node: Node<'t>,
    stack: &[Node<'t>],
) -> bool {
    let Some(slot @ None) = parents.get_mut(&node.id()) else {
        return false;
    };
    *slot = Some(stack.last().copied());
    true
}

fn finalize_parents<'t>(
    parents: HashMap<usize, Option<Option<Node<'t>>>>,
) -> HashMap<usize, Option<Node<'t>>> {
    parents
        .into_iter()
        .filter_map(|(id, parent)| parent.map(|parent| (id, parent)))
        .collect()
}

/// Report every `require` that is not a plain call; true when one may rebind the name.
fn require_concerns(source: &Source, root: Node, scan: &Scan, list: &mut Vec<Concern>) -> bool {
    let parents = require_parents(root, &scan.require_names);
    let mut shadows = false;
    for node in scan.require_names.iter().copied() {
        let parent = parents.get(&node.id()).copied().flatten();
        if starts_with(parent, node, &["call_expression"]) {
            continue;
        }
        list.push(concern(
            source,
            node,
            "Indirect require use is not resolved",
        ));
        // Reading `require.main` or `typeof require` does not rebind it; anything else might.
        let reads = starts_with(parent, node, &["member_expression", "subscript_expression"]);
        let typeof_use = parent.is_some_and(|parent| {
            parent.kind() == "unary_expression"
                && crate::tree::nodes::children(parent)
                    .into_iter()
                    .any(|child| child.kind() == "typeof")
        });
        shadows = shadows || !(reads || typeof_use);
    }
    for node in scan.require_members.iter().copied() {
        list.push(concern(source, node, "Unproven require member use"));
    }
    for node in scan.subscripts.iter().copied() {
        list.push(concern(source, node, "Computed require member use"));
    }
    let modules = scan.module_name;
    for node in scan.pairs.iter().copied() {
        let Some(key) = node.child(0) else { continue };
        let computed = key.kind() == "computed_property_name";
        let inner = if computed {
            key.named_child(0).unwrap_or(key)
        } else {
            key
        };
        let name = if inner.kind() == "string" {
            literal(Some(inner), source)
        } else {
            Some(source.text(inner))
        };
        // A computed key may select `require` from the module object by a name built at runtime.
        let runtime_name = computed && inner.kind() != "string";
        if name.as_deref() == Some("require") || (runtime_name && modules) {
            list.push(concern(
                source,
                node,
                "Indirect require binding is not resolved",
            ));
        }
    }
    shadows
}

/// Triple-slash directives count only before the first statement of the file.
fn leading_end(source: &Source, root: Node) -> usize {
    crate::tree::nodes::children(root)
        .into_iter()
        .find(|child| !matches!(child.kind(), "comment" | "hash_bang_line"))
        .map_or(source.data.len(), |child| child.start_byte())
}

/// The leading `/// <reference types="name" />` directives that the compiler honors (#686): a
/// type-only reference to the name, at the place of the comment. A directive after the first statement is
/// ignored by the compiler and by this reader. A file that the parser had to repair gives none:
/// its syntax error is already a gap.
pub(crate) fn type_directives(
    source: &Source,
    root: Node,
    scan: &Scan,
    type_roots: bool,
) -> Vec<Reference> {
    if root.has_error() || type_roots {
        return Vec::new();
    }
    let first = leading_end(source, root);
    let directive = |node: Node| {
        let (name, mode_override) = jsdoc::types_directive(&source.text(node))?;
        Some(Reference {
            form: Form::ImportType,
            specifier: Some(name),
            type_only: true,
            module_level: false,
            mode_override,
            span: source.span(node, None),
        })
    };
    let before = scan
        .comments
        .iter()
        .copied()
        .filter(|n| n.start_byte() < first);
    before.filter_map(directive).collect()
}

fn comment_concerns(
    source: &Source,
    root: Node,
    scan: &Scan,
    suffix: Option<Suffix>,
    type_roots: bool,
) -> Vec<Concern> {
    let mut list = Vec::new();
    // `tsc` reads JSDoc types only in JavaScript files; an unknown suffix keeps the gap.
    let jsdoc_scope = !matches!(
        suffix.and_then(Suffix::source_kind),
        Some(SourceKind::TypeScript | SourceKind::Declaration)
    );
    let first = leading_end(source, root);
    for node in scan.comments.iter().copied() {
        let body = source.text(node);
        let directive = if node.start_byte() < first {
            jsdoc::triple_slash(&body, type_roots)
        } else {
            None
        };
        // A `types` entry is no concern: it only adds globals, which the catalog does not model.
        if let Some(path) = directive {
            let reason = format!("Unobserved triple-slash reference: {path}");
            list.push(concern(source, node, &reason));
        }
        if jsdoc_scope && jsdoc::imports(&body) {
            list.push(concern(source, node, "JSDoc import is not observed"));
        }
    }
    list
}

/// `augmentations.augmentation_concerns`: `declare module "./x"` names a file of the project, as an
/// import does (#976). A bare name reaches one only through `paths` or `baseUrl`, or as the name
/// of the own package (#1632), and only in a module file; a wildcard name is a pattern. The
/// resolver is not asked: when the project has `paths` or `baseUrl`, such a bare name is a
/// concern.
fn augmentation_concerns(
    source: &Source,
    scan: &Scan,
    (module_file, reach): (bool, Reach),
) -> Vec<Concern> {
    let mut list = Vec::new();
    for node in scan.augmentations.iter().copied() {
        let text = source.text(node);
        let value: String = text
            .chars()
            .skip(1)
            .take(text.chars().count().saturating_sub(2))
            .collect();
        let own = reach
            .own_package
            .as_deref()
            .is_some_and(|name| classify_specifier(&value).package == name);
        let bare =
            module_file && (reach.aliased || own) && !value.is_empty() && !value.contains('*');
        if value.starts_with(['.', '/']) || bare {
            let reason = format!("Unobserved module augmentation: {value}");
            list.push(concern(source, node, &reason));
        }
    }
    list
}

/// The concerns of one file, in the order that `parse.parse` collects them.
pub(crate) fn read(
    source: &Source,
    root: Node,
    scan: &Scan,
    references: &[Reference],
    suffix: Option<Suffix>,
    augmenting: (bool, Reach),
) -> Found {
    let mut list = Vec::new();
    // `module[name]` can reach `require` without spelling it.
    let needed = contains(source.data, b"require") || contains(source.data, b"module");
    let shadows_require = needed && require_concerns(source, root, scan, &mut list);
    let mut loaders: Vec<Span> = references
        .iter()
        .filter(|item| matches!(item.specifier.as_deref(), Some("module" | "node:module")))
        .map(|item| item.span.clone())
        .collect();
    if contains(source.data, b"createRequire") {
        loaders.extend(scan.create_require.iter().map(|n| source.span(*n, None)));
    }
    // One gap per file: the first use already makes every later `require` unprovable.
    if let Some(first) = loaders
        .into_iter()
        .min_by_key(|span| (span.line, span.column))
    {
        list.push(Concern {
            reason: LOADER.to_owned(),
            span: first,
        });
    }
    if contains(source.data, b"/**") || contains(source.data, b"///") {
        list.extend(comment_concerns(
            source,
            root,
            scan,
            suffix,
            augmenting.1.type_roots,
        ));
    }
    if contains(source.data, b"module") {
        list.extend(augmentation_concerns(source, scan, augmenting));
    }
    Found {
        list,
        shadows_require,
    }
}
