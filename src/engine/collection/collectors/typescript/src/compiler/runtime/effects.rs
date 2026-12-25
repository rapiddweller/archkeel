// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Record scoped runtime effects and determine whether a scope is opaque.

use std::collections::{HashMap, HashSet};

use tsrs_ast::{Kind, Node};
use tsrs_core::P;

use crate::compiler::inputs::Result;

use super::operation::describe_operation;
use super::syntax::{of_kind, unwrap};
use crate::runtime::Effect;
pub(super) use crate::runtime::Kind as EffectKind;

/// How far a read of a global object can leave the project: a bare object can escape, a
/// plain member read cannot load a module, and a browser member read is also measured.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Unresolved,
    Plain,
    Browser,
}

pub(super) struct Read {
    pub(super) node: P<Node>,
    pub(super) operation: P<Node>,
    pub(super) access: Access,
}

#[derive(Clone, Copy)]
pub(super) enum Host {
    Project,
    Page { module: bool, ranged: bool },
}

impl Host {
    pub(super) fn exact_dynamic(self) -> bool {
        matches!(self, Self::Project | Self::Page { ranged: true, .. })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Site {
    pub(super) node: P<Node>,
    pub(super) scope: P<Node>,
    pub(super) in_with: bool,
}

pub(super) struct Facts {
    pub(super) host: Host,
    observations: Vec<Effect>,
    covered: Vec<P<Node>>,
    judged: HashSet<P<Node>>,
}

fn last_operand(node: P<Node>) -> Option<P<Node>> {
    let sequence = of_kind(Some(node), Kind::BinaryExpression)?.as_binary_expression();
    (sequence.operator_token().kind() == Kind::CommaToken).then(|| unwrap(sequence.right()))
}

impl Facts {
    pub(super) fn new(host: Host) -> Self {
        Self {
            host,
            observations: Vec::new(),
            covered: Vec::new(),
            judged: HashSet::new(),
        }
    }

    pub(super) fn effect(
        &mut self,
        kind: EffectKind,
        node: P<Node>,
        target: P<Node>,
        exact: bool,
    ) -> Result<()> {
        self.observations.push(Effect {
            kind,
            operation: describe_operation(node)?,
            exact,
        });
        // `(0, eval)(code)` calls its last operand, so this effect decides that operand too.
        let mut value = Some(target);
        while let Some(node) = value {
            self.judged.insert(node);
            value = last_operand(node);
        }
        self.covered.push(match self.host {
            Host::Project => target,
            Host::Page { .. } => node,
        });
        Ok(())
    }

    /// Hold a browser member that no other effect of the same node decides.
    pub(super) fn page_member(&mut self, node: P<Node>, name: &'static str) -> Result<()> {
        if !self.judged.contains(&node) {
            self.observations.push(Effect {
                kind: EffectKind::PageMember(name),
                operation: describe_operation(node)?,
                exact: false,
            });
        }
        Ok(())
    }

    /// `measured` is true when no binding of the file can hide the browser global.
    pub(super) fn reads(mut self, reads: Vec<Read>, measured: bool) -> Result<Vec<Effect>> {
        // Sweep sorted intervals to avoid a search for each read.
        self.covered.sort_unstable_by_key(|n| n.pos());
        let mut covered = self.covered.into_iter().peekable();
        let mut end = None;
        let page = match self.host {
            Host::Page { ranged: true, .. } => EffectKind::UnresolvedDispatch,
            _ => EffectKind::Unresolved,
        };
        for read in reads {
            let node = read.node;
            while let Some(at) = covered.next_if(|at| at.pos() <= node.pos()) {
                end = Some(end.map_or(at.end(), |old| std::cmp::max(old, at.end())));
            }
            if end.is_some_and(|end| end >= node.end()) {
                continue;
            }
            let (kind, operation, exact) = match (self.host, read.access) {
                (Host::Project, Access::Plain) => (EffectKind::GlobalRead, node, false),
                (Host::Project, Access::Browser) => {
                    (EffectKind::GlobalRead, read.operation, measured)
                }
                _ => (page, node, false),
            };
            self.observations.push(Effect {
                kind,
                operation: describe_operation(operation)?,
                exact,
            });
        }
        Ok(self.observations)
    }
}

pub(super) struct Opacity {
    eval: HashSet<P<Node>>,
    enclosing: HashMap<P<Node>, P<Node>>,
    cached: HashMap<P<Node>, bool>,
}

impl Opacity {
    pub(super) fn new(eval: HashSet<P<Node>>, enclosing: HashMap<P<Node>, P<Node>>) -> Self {
        Self {
            eval,
            enclosing,
            cached: HashMap::new(),
        }
    }

    pub(super) fn opaque(&mut self, entry: Site) -> bool {
        if entry.in_with || self.eval.is_empty() {
            return entry.in_with;
        }
        let mut visited = Vec::new();
        let mut scope = Some(entry.scope);
        let mut opaque = false;
        while let Some(node) = scope {
            if self.eval.contains(&node) {
                opaque = true;
                break;
            }
            if let Some(previous) = self.cached.get(&node) {
                opaque = *previous;
                break;
            }
            visited.push(node);
            scope = self.enclosing.get(&node).copied();
        }
        self.cached
            .extend(visited.into_iter().map(|node| (node, opaque)));
        opaque
    }
}
