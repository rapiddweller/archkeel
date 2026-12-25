// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One generated file that asks `ty` for a member of `self` or `cls` where `ty` names no target at
//! the call: in a branch that it holds for dead, as after `if hasattr(self, "x")` (AD-4408).

use std::collections::{BTreeSet, HashMap};

use ruff_db::files::system_path_to_file;
use ruff_db::system::SystemPath;
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ty_ide::{goto_definition, NavigationTarget, NavigationTargets};
use ty_project::{ProjectDatabase, SemanticDb};
use ty_text_size::TextSize as TyTextSize;

use super::checks::{self_param, span_key, SelfParam, SpanKey};
use crate::module::{plain_name, Module};

/// Git tracks no file in `.git`, so no scanned module has this path.
pub(super) const PATH: &str = "/repo/.git/archkeel_members.py";

#[derive(Default)]
pub(super) struct Questions<'a> {
    pub(super) text: String,
    /// The offsets of the class name and of the member name in the generated file.
    asked: HashMap<(SelfParam<'a>, String), (usize, usize)>,
}

impl<'a> Questions<'a> {
    pub(super) fn of(modules: &'a [Module]) -> Self {
        let mut found = Self::default();
        for module in modules {
            for class in module.tree.body.iter().filter_map(Stmt::as_class_def_stmt) {
                let alias = format!("c{}", found.text.len());
                found.text += &format!("from {} import {} as {alias}\n", module.name, class.name);
                found.ask(module, class, &alias);
            }
        }
        found
    }

    fn ask(&mut self, module: &'a Module, class: &'a StmtClassDef, path: &str) {
        for inner in class.body.iter().filter_map(Stmt::as_class_def_stmt) {
            self.ask(module, inner, &format!("{path}.{}", inner.name));
        }
        let names = called(class, span_key(&module.rel, &class.name));
        if names.is_empty() {
            return;
        }
        let owner = path.rfind('.').map_or(0, |dot| dot + 1);
        self.text += "def f(o: ";
        let named = self.text.len() + owner;
        self.text += &format!("{path}, t: type[{path}]):\n");
        for (own, name) in names {
            let receiver = if own.is_object { "o" } else { "t" };
            // `ty` skips the lines after a call that never returns. A lambda keeps each apart.
            self.text += &format!("    lambda: {receiver}.");
            let offset = self.text.len();
            self.text += &format!("{name}()\n");
            self.asked.insert((own, name), (named, offset));
        }
    }

    /// No answer for a class whose name gives another declaration in the generated file.
    pub(super) fn answer(
        &self,
        db: &ProjectDatabase,
        (own, name): (SelfParam<'_>, &str),
        span: impl Fn(&NavigationTarget) -> bool,
    ) -> Option<NavigationTargets> {
        let &(named, member) = self.asked.get(&(own, name.to_owned()))?;
        let file = db.program_file(system_path_to_file(db, SystemPath::new(PATH)).ok()?);
        let targets = |offset| {
            let offset = TyTextSize::new(u32::try_from(offset).ok()?);
            Some(goto_definition(db, file, offset)?.value)
        };
        let mut class = targets(named)?.into_iter();
        (class.next().is_some_and(|class| span(&class)) && class.next().is_none())
            .then(|| targets(member))?
    }
}

/// The names that the methods call on their first parameter, if only the class tells its type.
fn called<'a>(class: &StmtClassDef, span: SpanKey<'a>) -> BTreeSet<(SelfParam<'a>, String)> {
    let mut names = BTreeSet::new();
    for func in class.body.iter().filter_map(Stmt::as_function_def_stmt) {
        let Some((param, own)) = self_param(span, func).filter(|(_, own)| own.is_plain) else {
            continue;
        };
        any_over_body(&func.body, |expr| {
            let callee = expr.as_call_expr().map(|call| &*call.func);
            let member = callee.and_then(Expr::as_attribute_expr);
            let member = member.filter(|attr| plain_name(&attr.value) == Some(&param.name));
            names.extend(member.map(|attr| (own, attr.attr.to_string())));
            false
        });
    }
    names
}
