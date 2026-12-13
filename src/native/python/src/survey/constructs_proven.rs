// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module-level names that no written `Any` can hide behind (AD-3950): a class, an alias whose
//! value holds no `Any`, a type variable. A name is proven when its one binding is read and the
//! names that it uses are proven. The walk repeats until no name is added, so an alias may use a
//! name of another module.

use ruff_python_ast::{Expr, Stmt};

use super::super::binders::Binders;
use super::aliases::Aliases;
use super::annotation::{inspect, Types};
use crate::module::Module;

/// A project of aliases that use each other in a long chain stops here: the rest stays unproven.
const MAX_ROUNDS: usize = 8;

/// The decorators that return the class that they decorate.
const CLASS_KEEPING: &[&str] = &[
    "dataclasses.dataclass",
    "pydantic.dataclasses.dataclass",
    "typing.final",
    "typing.runtime_checkable",
    "typing_extensions.final",
    "typing_extensions.runtime_checkable",
    "functools.total_ordering",
    "enum.unique",
];

/// The callables that bind a name to a type variable. A call with a type argument (`bound=`,
/// a constraint, `default=`) is not read: only the name of the variable may be written.
const TYPE_MAKERS: &[&str] = &[
    "typing.TypeVar",
    "typing.ParamSpec",
    "typing.TypeVarTuple",
    "typing_extensions.TypeVar",
    "typing_extensions.ParamSpec",
    "typing_extensions.TypeVarTuple",
];

/// Fill `Types::checked` of every module. `types` and `binders` follow `modules`.
pub(super) fn prove(modules: &[Module], binders: &[Binders], types: &[Types<'_>]) {
    let aliases: Vec<Aliases> = modules.iter().map(Aliases::of).collect();
    for _ in 0..MAX_ROUNDS {
        let mut grown = false;
        for (index, module) in modules.iter().enumerate() {
            let one = Proof {
                module,
                binders: &binders[index],
                aliases: &aliases[index],
                types: &types[index],
            };
            grown |= one.round();
        }
        if !grown {
            break;
        }
    }
}

struct Proof<'a> {
    module: &'a Module,
    binders: &'a Binders,
    aliases: &'a Aliases,
    types: &'a Types<'a>,
}

impl Proof<'_> {
    /// Whether a name was added.
    fn round(&self) -> bool {
        if self.types.shadows.typing() {
            return false;
        }
        let mut grown = false;
        for stmt in &self.module.tree.body {
            grown |= self.statement(stmt);
        }
        grown
    }

    fn statement(&self, stmt: &Stmt) -> bool {
        let (target, value) = match stmt {
            Stmt::ClassDef(node) => {
                return self.keeping(&node.decorator_list) && self.insert(node.name.as_str());
            }
            Stmt::TypeAlias(node) => (&*node.name, Some(&*node.value)),
            Stmt::AnnAssign(node) if self.types.type_alias(&node.annotation, self.binders) => {
                (&*node.target, node.value.as_deref())
            }
            Stmt::Assign(node) if node.targets.len() == 1 => (&node.targets[0], Some(&*node.value)),
            _ => return false,
        };
        match (target, value) {
            (Expr::Name(name), Some(value)) => self.alias(name.id.as_str(), value),
            _ => false,
        }
    }

    /// Add `name` once. Only a name with one binding in the module is a proof.
    fn insert(&self, name: &str) -> bool {
        self.binders.annotation_count(name) == Some(1)
            && self
                .types
                .checked
                .borrow_mut()
                .insert(format!("{}.{name}", self.module.name))
    }

    fn keeping(&self, decorators: &[ruff_python_ast::Decorator]) -> bool {
        decorators.iter().all(|decorator| {
            let expr = &decorator.expression;
            let callee = expr.as_call_expr().map_or(expr, |call| &call.func);
            self.is_one_of(callee, CLASS_KEEPING)
        })
    }

    fn is_one_of(&self, expr: &Expr, targets: &[&str]) -> bool {
        // A source root can supply the package: its `dataclass` is then no trusted decorator.
        self.types
            .binding(expr, self.binders)
            .is_some_and(|target| {
                targets.contains(&target.as_str())
                    && !self.types.supplied(crate::module::first_part(&target))
            })
    }

    /// `TypeVar("T")`: one string and nothing that holds a type.
    fn bare_type_variable(&self, value: &Expr) -> bool {
        value.as_call_expr().is_some_and(|call| {
            self.is_one_of(&call.func, TYPE_MAKERS)
                && call.arguments.keywords.is_empty()
                && matches!(&*call.arguments.args, [Expr::StringLiteral(_)])
        })
    }

    fn alias(&self, name: &str, value: &Expr) -> bool {
        let qualified = format!("{}.{name}", self.module.name);
        if self.binders.annotation_count(name) != Some(1)
            || self.types.checked.borrow().contains(&qualified)
        {
            return false;
        }
        if self.bare_type_variable(value) {
            return self.insert(name);
        }
        // An alias may name itself (`"Json"` inside the value of `Json`): the walk assumes the name.
        self.types.checked.borrow_mut().insert(qualified.clone());
        let read = inspect(
            value,
            &self.module.name,
            &self.module.name,
            self.aliases,
            self.binders,
            self.types,
            true,
        );
        let proven = !read.found && !read.unread;
        if !proven {
            self.types.checked.borrow_mut().remove(&qualified);
        }
        proven
    }
}
