// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The references of a file, found once (`_script_alias_calls`, `_script_factory_uses` and
//! `_script_factory_publication_escape` read them).

use std::collections::HashMap;

use tree_sitter::Node;

use crate::kinds::K;
use crate::script_scope::is_root;
use crate::script_tree::Tree;

/// The references of a file, found once: the identifiers by name, and where an identifier makes
/// the aliases of its scope unprovable.
#[derive(Default)]
pub(crate) struct References<'t> {
    by_name: HashMap<String, Vec<(usize, Node<'t>)>>,
    /// The positions of the identifiers that hold an escape or a repair.
    bad: Vec<usize>,
    /// The paths that an assignment writes, without the root of the global object.
    pub(crate) routes: Vec<Vec<String>>,
}

impl<'t> References<'t> {
    pub(crate) fn new(tree: &Tree<'_, 't>, targets: &[(Node<'t>, Node<'t>)]) -> Self {
        let mut found = Self::default();
        for (at, node) in tree.nodes().iter().copied().enumerate() {
            if matches!(tree.k(node), K::Identifier | K::ShorthandPropertyIdentifier) {
                found.name(tree, at, node);
            }
        }
        found.routes = targets
            .iter()
            .map(|(_, target)| route(tree, *target))
            .collect();
        found
    }

    /// An identifier: found by its name, and bad where it has an escape or a repair.
    fn name(&mut self, tree: &Tree<'_, 't>, at: usize, node: Node<'t>) {
        self.by_name
            .entry(tree.text(node))
            .or_default()
            .push((at, node));
        if !crate::tree::cx::Cx::valid_unicode_member_name(&tree.cx, node) || tree.in_error(node) {
            self.bad.push(at);
        }
    }

    /// Whether an identifier in the range holds an escape or a repair.
    pub(crate) fn any_bad(&self, range: (usize, usize)) -> bool {
        let first = self.bad.partition_point(|at| *at < range.0);
        self.bad.get(first).is_some_and(|at| *at < range.1)
    }

    /// The references to `name` inside the range, in document order.
    pub(crate) fn named(
        &self,
        name: &str,
        range: (usize, usize),
    ) -> impl Iterator<Item = Node<'t>> + '_ {
        let list: &[(usize, Node<'t>)] = self.by_name.get(name).map_or(&[], Vec::as_slice);
        let first = list.partition_point(|(at, _)| *at < range.0);
        list.iter()
            .skip(first)
            .take_while(move |(at, _)| *at < range.1)
            .map(|(_, node)| *node)
    }
}

/// The path that an assignment target writes, without the root of the global object.
fn route<'t>(tree: &Tree<'_, 't>, target: Node<'t>) -> Vec<String> {
    let route = tree.static_path(target);
    match route.first() {
        Some(first) if is_root(first) => route.iter().skip(1).cloned().collect(),
        _ => route,
    }
}
