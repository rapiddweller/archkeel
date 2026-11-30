// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a script destructures from the global object (`_script_destructures`).

use tree_sitter::Node;

use crate::kinds::{F, K};
use crate::script_names::bound_scope;
use crate::script_scope::is_root;
use crate::script_syntax::Producer;
use crate::script_types::{Member, ScriptDestructure};
use crate::tree::nodes::named_children;

impl<'x, 'a, 't> Producer<'x, 'a, 't> {
    /// `_script_destructures`: `const { a, b } = window.object`.
    pub(crate) fn destructures(&self) -> Vec<ScriptDestructure> {
        self.collect_nodes(|node| self.destructure(node))
    }

    /// The destructuring that a declarator makes, when its members are names that the file binds
    /// once.
    fn destructure(&self, node: Node<'t>) -> Option<ScriptDestructure> {
        let tree = self.tree;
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
        let members = self.destructured_members(name, node)?;
        (!members.is_empty()).then(|| ScriptDestructure {
            span: tree.span(property),
            path,
            members,
        })
    }

    /// The members of an object pattern; `None` where one of them is not a name that the file
    /// binds once.
    fn destructured_members(&self, pattern: Node<'t>, node: Node<'t>) -> Option<Vec<Member>> {
        let tree = self.tree;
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
}
