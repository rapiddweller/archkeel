// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a script destructures from the global object (`_script_destructures`).

use tree_sitter::Node;

use crate::kinds::{F, K};
use crate::script_names::bound_scope;
use crate::script_scope::is_root;
use crate::script_tree::Tree;
use crate::script_types::{Member, ScriptDestructure};
use crate::source::Span;
use crate::tree::nodes::named_children;

/// `_script_destructures`: `const { a, b } = window.object`.
pub(crate) fn destructures(tree: &Tree<'_, '_>) -> Vec<ScriptDestructure> {
    tree.nodes()
        .iter()
        .filter_map(|node| destructure(tree, *node))
        .collect()
}

/// The destructuring that a declarator makes when the file binds each member once.
fn destructure<'t>(tree: &Tree<'_, 't>, node: Node<'t>) -> Option<ScriptDestructure> {
    if tree.k(node) != K::VariableDeclarator {
        return None;
    }
    let (name, value) = (tree.field(node, F::Name)?, tree.field(node, F::Value)?);
    let kind = tree.field(tree.parent(node)?, F::Kind)?;
    if tree.k(name) != K::ObjectPattern
        || tree.k(value) != K::MemberExpression
        || tree.k(kind) != K::Const
    {
        return None;
    }
    let path = tree.static_path(value);
    let property = tree.field(value, F::Property)?;
    let [root, _] = path.as_slice() else {
        return None;
    };
    if !is_root(root) || !tree.script_free(value, node) {
        return None;
    }
    let members = destructured_members(tree, name, node)?;
    let span: Span = tree.span(property);
    (!members.is_empty()).then_some(ScriptDestructure {
        span,
        path,
        members,
    })
}

/// The members of an object pattern; `None` if the file does not bind each member once.
fn destructured_members<'t>(
    tree: &Tree<'_, 't>,
    pattern: Node<'t>,
    node: Node<'t>,
) -> Option<Vec<Member>> {
    let mut members = Vec::new();
    for pair in named_children(pattern) {
        let shorthand = tree.k(pair) == K::ShorthandPropertyIdentifierPattern;
        let key = if shorthand {
            Some(pair)
        } else {
            tree.field(pair, F::Key)
        };
        let local = if shorthand {
            Some(pair)
        } else {
            tree.field(pair, F::Value)
        };
        let (key, local) = (key?, local?);
        let plain = matches!(
            tree.k(local),
            K::Identifier | K::ShorthandPropertyIdentifierPattern
        ) && crate::tree::cx::Cx::valid_unicode_member_name(&tree.cx, key)
            && crate::tree::cx::Cx::valid_unicode_member_name(&tree.cx, local);
        let spelling = tree.text(local);
        let bound = bound_scope(tree, node, &spelling)
            .is_some_and(|scope| tree.binding_count(scope, &spelling) == 1);
        if !plain || !bound {
            return None;
        }
        members.push((tree.text(key), spelling, tree.span(key)));
    }
    Some(members)
}
