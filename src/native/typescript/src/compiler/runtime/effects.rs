// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Record scoped runtime effects and determine whether a scope is opaque.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use tsrs_ast::Node;
use tsrs_core::P;

use crate::compiler::inputs::Result;

use super::operation::{Operation, describe_operation};

#[derive(Serialize)]
pub(in crate::compiler) struct Effect {
    pub(in crate::compiler) kind: EffectKind,
    pub(in crate::compiler) operation: Operation,
    pub(in crate::compiler) exact: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::compiler) enum EffectKind {
    Write,
    Dynamic,
    Export,
    Unresolved,
    UnresolvedDispatch,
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
}

impl Facts {
    pub(super) fn new(host: Host) -> Self {
        Self {
            host,
            observations: Vec::new(),
            covered: Vec::new(),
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
        self.covered.push(match self.host {
            Host::Project => target,
            Host::Page { .. } => node,
        });
        Ok(())
    }

    pub(super) fn reads(mut self, reads: Vec<P<Node>>) -> Result<Vec<Effect>> {
        // Sweep sorted intervals to avoid a search for each read.
        self.covered.sort_unstable_by_key(|n| n.pos());
        let mut covered = self.covered.into_iter().peekable();
        let mut end = None;
        let kind = match self.host {
            Host::Page { ranged: true, .. } => EffectKind::UnresolvedDispatch,
            _ => EffectKind::Unresolved,
        };
        for node in reads {
            while let Some(at) = covered.next_if(|at| at.pos() <= node.pos()) {
                end = Some(end.map_or(at.end(), |old| std::cmp::max(old, at.end())));
            }
            if end.is_none_or(|end| end < node.end()) {
                self.observations.push(Effect {
                    kind,
                    operation: describe_operation(node)?,
                    exact: false,
                });
            }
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
