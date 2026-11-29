// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The receiver proofs of a read of a re-exported module name (AD-1540, #2142). The read is a
//! site unless its receiver is provably no module; see `hazards_class.rs` for the proven classes.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::name::Name;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtAssign, StmtFunctionDef};

use super::class::Classes;

/// What the function that is being read proves about a receiver (AD-1540).
#[derive(Clone, Default)]
pub(super) struct View {
    /// The locals of the outermost function that hold one plain value.
    pub(super) plain: HashSet<String>,
}

/// The assignments of a function body, without the bodies of nested functions and classes.
pub(super) struct Assigns<'a>(pub(super) Vec<&'a StmtAssign>);

impl<'a> Visitor<'a> for Assigns<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {}
            Stmt::Assign(node) => self.0.push(node),
            _ => visitor::walk_stmt(self, stmt),
        }
    }
}

/// What the module and the scan prove about names: the proven classes, the import bindings, the
/// names that the module binds once and the names that `global` or `nonlocal` takes.
pub(super) struct Facts<'n> {
    pub(super) classes: &'n Classes,
    pub(super) module: &'n str,
    pub(super) imports: HashMap<String, Vec<String>>,
    /// The names that an import statement binds itself, without alias propagation.
    pub(super) direct: HashMap<String, Vec<String>>,
    pub(super) single: &'n HashSet<String>,
    pub(super) taken: HashSet<String>,
}

impl View {
    /// The locals that an outermost function proves for its body.
    pub(super) fn enter(&mut self, facts: &Facts, stmt: &Stmt, depth: usize) {
        if let Stmt::FunctionDef(def) = stmt {
            if depth == 0 {
                self.plain = facts.plain_of(def);
            }
        }
    }

    /// The locals after a statement: an outermost statement gives back its own.
    pub(super) fn leave(&mut self, depth: usize, saved: View) {
        if depth == 0 {
            *self = saved;
        }
    }

    /// True when the receiver of an attribute read is provably no module: a local that holds one
    /// plain value, or a plain value itself. `self` is no proof: `K.go(util)` calls the method
    /// with a module. A parameter, an attribute and a call result stay unknown (AD-1540).
    pub(super) fn other(&self, facts: &Facts, receiver: &Expr) -> bool {
        match receiver {
            Expr::Name(node) => {
                let id = Name::as_str(&node.id);
                !facts.imports.contains_key(id) && self.plain.contains(id)
            }
            other => facts.plain_value(other),
        }
    }
}

impl Facts<'_> {
    /// A value that is no module: a literal, a display, a comprehension, or an instance of a
    /// proven class (AD-1540).
    pub(super) fn plain_value(&self, expr: &Expr) -> bool {
        match expr {
            Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::FString(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::Set(_)
            | Expr::Dict(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_) => true,
            Expr::Call(call) => self.constructs(&call.func),
            _ => false,
        }
    }

    /// A call of a name that is bound once, to a proven class of the scan.
    fn constructs(&self, callee: &Expr) -> bool {
        let Expr::Name(node) = callee else {
            return false;
        };
        let id = Name::as_str(&node.id);
        let once = !self.taken.contains(id) && self.single.contains(id);
        once && match self.direct.get(id).map(Vec::as_slice) {
            Some([origin]) => self.classes.contains(origin),
            Some(_) => false,
            None => self.classes.contains(&format!("{}.{id}", self.module)),
        }
    }

    /// The locals of an outermost function that hold one plain value (AD-1540).
    pub(super) fn plain_of(&self, def: &StmtFunctionDef) -> HashSet<String> {
        let mut assigns = Assigns(Vec::new());
        assigns.visit_body(&def.body);
        let mut plain = HashSet::new();
        for node in assigns.0 {
            let [Expr::Name(target)] = node.targets.as_slice() else {
                continue;
            };
            let id = Name::as_str(&target.id);
            let once = !self.taken.contains(id) && self.single.contains(id);
            if once && self.plain_value(&node.value) {
                plain.insert(id.to_owned());
            }
        }
        plain
    }
}
