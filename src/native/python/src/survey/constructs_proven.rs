// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The classes of the project that a written type name cannot hide `Any` behind (AD-3950). A
//! class is proven when it has no decorator, no class keyword and no metaclass, and each base is
//! a plain name of a proven class, a builtin class or a name of the table of `read_names`. The
//! walk repeats until no class is added, so a base may come from another module. A cycle of
//! bases is never proven.

use ruff_python_ast::{Expr, Stmt};

use super::super::binders::Binders;
use super::annotation::Types;
use crate::module::builtin_roles::{self, Role};
use crate::module::Module;

/// A project of classes that derive from each other in a long chain stops here: the rest stays unproven.
const MAX_ROUNDS: usize = 8;

/// Fill `Types::classes`. `types` and `binders` follow `modules`.
pub(super) fn classes(modules: &[Module], binders: &[Binders], types: &[Types<'_>]) {
    if types.first().is_none_or(|first| first.shadows.typing()) {
        return;
    }
    for _ in 0..MAX_ROUNDS {
        let mut grown = false;
        for ((module, binders), types) in modules.iter().zip(binders).zip(types) {
            let defined = module.tree.body.iter().filter_map(Stmt::as_class_def_stmt);
            for node in defined {
                grown |= class(module, binders, types, node);
            }
        }
        if !grown {
            break;
        }
    }
}

/// Whether the class was added.
fn class(
    module: &Module,
    binders: &Binders,
    types: &Types<'_>,
    node: &ruff_python_ast::StmtClassDef,
) -> bool {
    let name = node.name.as_str();
    let plain = node.decorator_list.is_empty()
        && node.type_params.is_none()
        && node.arguments.as_ref().is_none_or(|arguments| {
            arguments.keywords.is_empty()
                && arguments
                    .args
                    .iter()
                    .all(|base| proven_base(base, binders, types))
        });
    // Only a name with one binding in the module is a proof.
    plain
        && binders.annotation_count(name) == Some(1)
        && types
            .classes
            .borrow_mut()
            .insert(format!("{}.{name}", module.name))
}

fn proven_base(base: &Expr, binders: &Binders, types: &Types<'_>) -> bool {
    if let Expr::Name(name) = base {
        let id = name.id.as_str();
        let builtin = (builtin_roles::has(id, Role::ANNOTATION)
            || crate::survey::call_count::builtin_exception(id))
            && binders.annotation_count(id) == Some(0);
        if builtin {
            return true;
        }
    }
    types
        .binding(base, binders)
        .is_some_and(|target| types.class_known(&target))
}
