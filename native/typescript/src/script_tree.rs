// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The data of the tree of one file: the named nodes in document order, the scopes that bind each
//! name and the answers that the tree keeps, with the accessors that read them. The questions on it
//! live in `script_scope.rs`, `script_flags.rs` and `script_names.rs`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

use tree_sitter::Node;

use crate::kinds::{F, K};
use crate::layout::{IdHasher, IdMap, Layout, IN_ERROR, IN_FUNCTION, IN_TYPE, NONE};
use crate::scope::assignment_targets;
use crate::source::Span;
use crate::tree::cx::Cx;
use crate::tree::nodes::children;

pub(crate) type Names = HashMap<String, u32>;

/// A scope that binds a name, with the range of its subtree and the nearest scope that binds the
/// same name and holds it (`up`, or `NONE`).
pub(crate) struct ScopeEntry {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) scope: u32,
    pub(crate) up: u32,
}

/// An immediately called function of a script: its call ID and the names that it gives the roots.
#[derive(Clone)]
pub(crate) struct Wrapper {
    pub call_id: usize,
    pub aliases: Vec<String>,
    /// The same names as a set, for the question "is this name an alias".
    pub names: HashSet<String>,
}

pub(crate) struct Tree<'a, 't> {
    pub cx: Cx<'a>,
    pub root: Node<'t>,
    /// The named nodes in document order (`_walk`).
    nodes: &'a [Node<'t>],
    /// The position of a node in `nodes`, by its id, and the end of its subtree.
    pub(crate) position: &'a IdMap<usize>,
    pub(crate) subtree_end: &'a [u32],
    /// The parent of each node of `nodes`. `Node::parent` of the parser climbs from the root and
    /// costs the depth times the width, so the climb of a question reads this table.
    pub(crate) parents: &'a [u32],
    pub bindings: IdMap<Names>,
    pub ambiguous: HashSet<usize, BuildHasherDefault<IdHasher>>,
    /// Per position: the flags `IN_ERROR`, `IN_TYPE` and `IN_FUNCTION` of the node.
    pub(crate) flags: &'a mut [u8],
    /// The answers of the climbs over the scopes, by name and by the node where the climb starts.
    pub(crate) memo: RefCell<Memo>,
    /// The scopes that bind each name, in document order (`index_scopes`).
    pub(crate) names_index: HashMap<String, Vec<ScopeEntry>>,
}

/// What `Tree` answers once and keeps: the wrapper of a node and the call chains.
#[derive(Default)]
pub(crate) struct Memo {
    /// `wrapper` of each node that was asked for: the call of a wrapper has the arguments read once.
    pub(crate) wrappers: IdMap<Option<Wrapper>>,
    /// `leads_to_call` by position: 0 not known, 1 no, 2 yes.
    pub(crate) calls: Vec<u8>,
}

impl<'a, 't> Tree<'a, 't> {
    /// The tree of a file from the layout that the walk recorded.
    pub(crate) fn from_layout(cx: Cx<'a>, root: Node<'t>, layout: &'a mut Layout<'t>) -> Self {
        Self {
            cx,
            root,
            nodes: &layout.nodes,
            position: &layout.position,
            subtree_end: &layout.ends,
            parents: &layout.parents,
            bindings: IdMap::default(),
            ambiguous: HashSet::default(),
            flags: &mut layout.flags,
            memo: RefCell::new(Memo::default()),
            names_index: HashMap::new(),
        }
    }

    /// Read the recorded nodes in document order.
    pub(crate) fn nodes(&self) -> &'a [Node<'t>] {
        self.nodes
    }

    /// The node at a recorded position.
    pub(crate) fn node_at(&self, at: usize) -> Option<Node<'t>> {
        self.nodes.get(at).copied()
    }

    /// The recorded node with this ID.
    pub(crate) fn node_by_id(&self, id: usize) -> Option<Node<'t>> {
        self.node_at(*self.position.get(&id)?)
    }

    /// The spans of scopes with unknown bindings, in document order.
    pub(crate) fn ambiguous_spans(&self) -> Vec<Span> {
        self.nodes()
            .iter()
            .filter(|node| self.ambiguous.contains(&node.id()))
            .map(|node| self.span(*node))
            .collect()
    }

    pub(crate) fn k(&self, node: Node) -> K {
        self.cx.k(node)
    }

    pub(crate) fn text(&self, node: Node) -> String {
        self.cx.text(node)
    }

    pub(crate) fn field(&self, node: Node<'t>, field: F) -> Option<Node<'t>> {
        self.cx.field(node, field)
    }

    /// Whether the value that the assignment `owner` gives `target` can be no function (AD-1470).
    /// Only a target that is the whole left side has the right side as its value: a destructuring
    /// target takes a part of the right side, or a default that the right side does not show.
    pub(crate) fn gives_no_function(&self, owner: Node<'t>, target: Node<'t>) -> bool {
        let direct = self
            .field(owner, F::Left)
            .is_some_and(|left| self.cx.unwrapped(left).id() == self.cx.unwrapped(target).id());
        let assignment = matches!(
            self.k(owner),
            K::AssignmentExpression | K::AugmentedAssignmentExpression
        );
        direct
            && assignment
            && self.field(owner, F::Right).is_some_and(|value| {
                crate::script_types::no_function(value, &|n| self.cx.unwrapped(n))
            })
    }

    pub(crate) fn span(&self, node: Node) -> Span {
        self.cx.span(node)
    }

    /// Whether `member` is `reference.name`: the reference is its object, the path has two names
    /// and the name is a valid member name.
    pub(crate) fn is_plain_member(
        &self,
        reference: Node<'t>,
        member: Node<'t>,
        property: Option<Node<'t>>,
    ) -> bool {
        self.k(member) == K::MemberExpression
            && self.is_field_of_parent(reference, F::Object)
            && self.static_path(member).len() == 2
            && property.is_some_and(|property| Cx::valid_unicode_member_name(&self.cx, property))
    }

    /// Whether `node` is the field `field` of its parent.
    pub(crate) fn is_field_of_parent(&self, node: Node<'t>, field: F) -> bool {
        self.parent(node)
            .and_then(|parent| self.field(parent, field))
            .is_some_and(|found| found.id() == node.id())
    }

    /// `node.parent`, from the table of the file.
    pub(crate) fn parent(&self, node: Node<'t>) -> Option<Node<'t>> {
        let Some(at) = self.pos(node) else {
            return node.parent();
        };
        let above = self
            .parents
            .get(at)
            .copied()
            .filter(|above| *above != NONE)?;
        self.node_at(above as usize)
    }

    /// `_ancestors`.
    pub(crate) fn ancestors(&self, node: Node<'t>) -> impl Iterator<Item = Node<'t>> + '_ {
        std::iter::successors(self.parent(node), |parent| self.parent(*parent))
    }

    /// The position of a node in the document order.
    pub(crate) fn pos(&self, node: Node) -> Option<usize> {
        self.position.get(&node.id()).copied()
    }

    /// `parse._in_error`: the node holds a repair, or lies inside one.
    pub(crate) fn in_error(&self, node: Node<'t>) -> bool {
        node.has_error() || self.flag(node, IN_ERROR)
    }

    /// `parse._in_type`.
    pub(crate) fn in_type(&self, node: Node<'t>) -> bool {
        self.flag(node, IN_TYPE)
    }

    /// The node lies inside a function declaration, a function expression, an arrow function or a
    /// method.
    pub(crate) fn inside_function(&self, node: Node<'t>) -> bool {
        self.flag(node, IN_FUNCTION)
    }

    /// The nodes of the subtree of `node` in document order, the node first (`_walk`).
    pub(crate) fn subtree(&self, node: Node) -> &[Node<'t>] {
        match self.position.get(&node.id()) {
            Some(&at) => self.nodes.get(at..self.end_of(at)).unwrap_or(&[]),
            None => &[],
        }
    }

    /// The end of the subtree of the node at a position.
    pub(crate) fn end_of(&self, at: usize) -> usize {
        self.subtree_end.get(at).map_or(at, |end| *end as usize)
    }

    /// The document-order range of the subtree of `node`.
    pub(crate) fn range(&self, node: Node) -> (usize, usize) {
        match self.position.get(&node.id()) {
            Some(&at) => (at, self.end_of(at)),
            None => (0, 0),
        }
    }

    pub(crate) fn at(&self, node: Node) -> usize {
        self.position.get(&node.id()).copied().unwrap_or(0)
    }

    /// The child that is not wrapped in parentheses.
    pub(crate) fn unparenthesized(&self, node: Node<'t>) -> Node<'t> {
        let mut node = node;
        while self.k(node) == K::ParenthesizedExpression {
            match node.named_child(0) {
                Some(child) => node = child,
                None => break,
            }
        }
        node
    }

    /// `while value is not None and kind is PARENTHESIZED: value = first named child`: ends with
    /// `None` for an empty pair of parentheses.
    pub(crate) fn strip_parentheses(&self, node: Option<Node<'t>>) -> Option<Node<'t>> {
        let mut value = node;
        while let Some(current) = value {
            if self.k(current) != K::ParenthesizedExpression {
                break;
            }
            value = current.named_child(0);
        }
        value
    }

    pub(crate) fn has_child_kind(&self, node: Node, kind: K) -> bool {
        children(node)
            .into_iter()
            .any(|child| self.k(child) == kind)
    }

    /// Whether a flag holds for the node.
    pub(crate) fn flag(&self, node: Node, bit: u8) -> bool {
        let at = self.pos(node);
        at.and_then(|at| self.flags.get(at))
            .is_some_and(|flags| flags & bit != 0)
    }

    /// `_static_path`: the names of `a`, `a.b` and `a.b.c`; empty for any other node.
    pub(crate) fn static_path(&self, node: Node<'t>) -> Vec<String> {
        // The members of the chain, outermost first; the base decides the rest.
        let mut names: Vec<String> = Vec::new();
        let mut at = node;
        loop {
            match self.k(at) {
                K::Identifier
                | K::PropertyIdentifier
                | K::ShorthandPropertyIdentifier
                | K::ShorthandPropertyIdentifierPattern => return self.base(names, at),
                K::MemberExpression => match self.member(at, &mut names) {
                    Some(receiver) => at = receiver,
                    None => return Vec::new(),
                },
                _ => return Vec::new(),
            }
        }
    }

    /// The path of a chain that ends at the name `at`.
    fn base(&self, mut names: Vec<String>, at: Node<'t>) -> Vec<String> {
        names.push(self.text(at));
        names.reverse();
        names
    }

    /// One member of a chain: its name is kept, and its receiver is the next node to read.
    fn member(&self, at: Node<'t>, names: &mut Vec<String>) -> Option<Node<'t>> {
        let receiver = self.field(at, F::Object)?;
        let name = self.field(at, F::Property)?;
        if self.k(name) != K::PropertyIdentifier {
            return None;
        }
        names.push(self.text(name));
        Some(receiver)
    }

    /// `_declaration_name`.
    pub(crate) fn declaration_name(&self, node: Node<'t>) -> bool {
        let Some(parent) = self.parent(node) else {
            return false;
        };
        [F::Name, F::Pattern, F::Alias].into_iter().any(|field| {
            self.field(parent, field)
                .is_some_and(|found| found.id() == node.id())
        }) || self.k(parent) == K::NamespaceExport
            || (self.k(parent) == K::PairPattern
                && self
                    .field(parent, F::Key)
                    .is_some_and(|key| key.id() == node.id()))
    }

    /// `_script_assignment_targets`.
    pub(crate) fn script_targets(&self, node: Node<'t>) -> Vec<Node<'t>> {
        let kind = self.k(node);
        let left = match kind {
            K::AssignmentExpression | K::AugmentedAssignmentExpression | K::ForInStatement => {
                self.field(node, F::Left)
            }
            K::UpdateExpression => self.field(node, F::Argument),
            K::UnaryExpression if self.has_child_kind(node, K::Delete) => {
                self.field(node, F::Argument)
            }
            _ => None,
        };
        left.map_or_else(Vec::new, |pattern| assignment_targets(&self.cx, pattern))
    }
}
