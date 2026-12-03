// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Methods whose class may be a declaration rather than an implementation.

use std::collections::{HashMap, HashSet};

use archkeel_facts::ids::ModuleName;
use archkeel_facts::type_shape::Binding;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

use super::shape_names::{Hidden, Names};
use crate::module::Module;
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;

pub(in crate::survey) fn decisions(
    module: &Module,
    binders: &Binders,
    bound: &Bound,
    imports: &[&Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
) -> HashSet<TextSize> {
    let names = Names::of((&module.name, bound), binders, imports, sets);
    let mut walk = Declarations {
        names: &names,
        binders,
        class: None,
        in_function: false,
        found: HashSet::new(),
    };
    walk.visit_body(&module.tree.body);
    walk.found
}

pub(in crate::survey) fn by_module(
    imports: &[Record<ImportFact>],
) -> HashMap<&str, Vec<&Record<ImportFact>>> {
    let mut found: HashMap<&str, Vec<&Record<ImportFact>>> = HashMap::new();
    for record in imports {
        found
            .entry(ModuleName::as_str(
                &ImportFact::data(&record.data).source_module,
            ))
            .or_default()
            .push(record);
    }
    found
}

struct Declarations<'a> {
    names: &'a Names<'a>,
    binders: &'a Binders,
    class: Option<ClassBody>,
    in_function: bool,
    found: HashSet<TextSize>,
}

enum ClassBody {
    Implementation,
    Unread,
}

impl Declarations<'_> {
    fn decorator_is_unread(&self, node: &StmtFunctionDef) -> bool {
        if matches!(&node.decorator_list[..], []) {
            return false;
        }
        let [decorator] = node.decorator_list.as_slice() else {
            return true;
        };
        let Expr::Name(name) = &decorator.expression else {
            return true;
        };
        self.class.is_none()
            || !matches!(&*name.id, "staticmethod" | "classmethod" | "property")
            || !self.binders.builtin_visible(&name.id)
    }

    fn class_body(&self, node: &StmtClassDef) -> ClassBody {
        if !matches!(node.decorator_list.as_slice(), []) {
            return ClassBody::Unread;
        }
        let Some(arguments) = &node.arguments else {
            return ClassBody::Implementation;
        };
        if !matches!(arguments.keywords.as_slice(), [])
            || (!matches!(arguments.args.as_slice(), [])
                && (self.class.is_some() || self.in_function))
        {
            return ClassBody::Unread;
        }
        if arguments.args.iter().all(|base| {
            matches!(
                self.names.binding(base, &Hidden::default()),
                Binding::Builtin { .. }
            )
        }) {
            ClassBody::Implementation
        } else {
            ClassBody::Unread
        }
    }

    fn unread(&self, node: &StmtFunctionDef) -> bool {
        matches!(self.class, Some(ClassBody::Unread))
            || self.decorator_is_unread(node)
            || self.binders.count(&node.name.id) != Some(1)
    }
}

impl<'a> Visitor<'a> for Declarations<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let (class, function) = match stmt {
            Stmt::ClassDef(node) => (Some(self.class_body(node)), self.in_function),
            Stmt::FunctionDef(node) => {
                if self.unread(node) {
                    self.found.insert(node.start());
                }
                (None, true)
            }
            _ => {
                visitor::walk_stmt(self, stmt);
                return;
            }
        };
        let old_class = std::mem::replace(&mut self.class, class);
        let old_function = std::mem::replace(&mut self.in_function, function);
        visitor::walk_stmt(self, stmt);
        self.class = old_class;
        self.in_function = old_function;
    }
}
