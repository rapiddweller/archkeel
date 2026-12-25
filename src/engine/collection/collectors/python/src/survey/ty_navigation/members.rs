// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One generated file that asks `ty` once for each member that the methods of a class call on
//! their own object or class. At the call itself, `ty` names no target in a branch that it
//! holds for dead, such as the `else` of `if hasattr(self, "x")` (AD-4408).

use std::collections::{BTreeSet, HashMap};

use ruff_db::files::system_path_to_file;
use ruff_db::system::SystemPath;
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ruff_text_size::Ranged;
use ty_ide::{goto_definition, NavigationTargets};
use ty_project::{ProjectDatabase, SemanticDb};
use ty_text_size::TextSize as TyTextSize;

use super::checks::{first_param, has_decorator, receives_class, span_key, SelfParam, SpanKey};
use super::target_span;
use crate::module::{plain_name, Module};

pub(super) const PATH: &str = "/repo/archkeel_members_.py";

/// The targets by the receiver of the call and the member name.
pub(super) type Answers<'a> = HashMap<(SelfParam<'a>, String), NavigationTargets>;

struct Asked<'a> {
    class: SpanKey<'a>,
    /// The offset of the class name in the generated file.
    named: usize,
    members: Vec<(SelfParam<'a>, String, usize)>,
}

#[derive(Default)]
pub(super) struct Questions<'a> {
    pub(super) text: String,
    asked: Vec<Asked<'a>>,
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
        let names = called(class);
        if !names.is_empty() {
            let owner = path.rfind('.').map_or(0, |dot| dot + 1);
            self.text += "def f(o: ";
            let named = self.text.len() + owner;
            self.text += &format!("{path}, t: type[{path}]):\n");
            let class = span_key(&module.rel, &class.name);
            let mut members = Vec::new();
            for (is_object, name) in names {
                let receiver = if is_object { "o" } else { "t" };
                // `ty` skips the lines after a call that never returns. A lambda keeps each apart.
                self.text += &format!("    lambda: {receiver}.");
                let own = SelfParam { class, is_object };
                members.push((own, name.clone(), self.text.len()));
                self.text += &format!("{name}()\n");
            }
            self.asked.push(Asked {
                class,
                named,
                members,
            });
        }
        for inner in class.body.iter().filter_map(Stmt::as_class_def_stmt) {
            self.ask(module, inner, &format!("{path}.{}", inner.name));
        }
    }

    /// Leaves out a class whose name gives another declaration in the generated file.
    pub(super) fn answers(self, db: &ProjectDatabase, root: &SystemPath) -> Answers<'a> {
        let mut answers = Answers::new();
        let Ok(file) = system_path_to_file(db, SystemPath::new(PATH)) else {
            return answers;
        };
        let file = db.program_file(file);
        let targets = |offset: usize| {
            let offset = TyTextSize::new(u32::try_from(offset).ok()?);
            Some(goto_definition(db, file, offset)?.value)
        };
        for asked in self.asked {
            let mut named = targets(asked.named).into_iter().flatten();
            let class = named
                .next()
                .and_then(|target| target_span(db, root, &target));
            if class != Some(asked.class) || named.next().is_some() {
                continue;
            }
            for (own, name, offset) in asked.members {
                answers.extend(targets(offset).map(|found| ((own, name), found)));
            }
        }
        answers
    }
}

/// The names that the methods call on their first parameter, and if it holds an object.
fn called(class: &StmtClassDef) -> BTreeSet<(bool, String)> {
    let mut names = BTreeSet::new();
    for func in class.body.iter().filter_map(Stmt::as_function_def_stmt) {
        let Some(own) = first_param(func).filter(|_| !has_decorator(func, "staticmethod")) else {
            continue;
        };
        any_over_body(&func.body, |expr| {
            let name = called_on(expr, own.name.as_str());
            names.extend(name.map(|name| (!receives_class(func), name)));
            false
        });
    }
    names
}

fn called_on(expr: &Expr, receiver: &str) -> Option<String> {
    let Expr::Attribute(attr) = &*expr.as_call_expr()?.func else {
        return None;
    };
    (plain_name(&attr.value) == Some(receiver)).then(|| attr.attr.to_string())
}
