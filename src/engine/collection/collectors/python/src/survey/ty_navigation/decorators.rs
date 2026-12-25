// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which decorated functions keep their written body, so that a call can link to them (AD-520).

use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};

use archkeel_facts::{Record, SymbolFact};
use ruff_db::files::system_path_to_file;
use ruff_db::source::source_text;
use ruff_db::system::SystemPath;
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};
use ruff_text_size::Ranged;
use ty_ide::goto_definition;
use ty_project::{ProjectDatabase, SemanticDb};
use ty_text_size::TextSize as TyTextSize;

use super::checks::SpanKey;
use crate::module::{plain_name, Module};
use crate::survey::bound::Bound;

/// The `contextlib` declarations that `ty` contains.
const CONTEXTLIB: &str = "stdlib/contextlib.pyi";

/// The functions of `decorated` that one statement binds and whose only decorator runs their body.
pub(super) fn written_bodies<'a>(
    (db, root): (&ProjectDatabase, &SystemPath),
    modules: &'a [Module],
    decorated: &HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
) -> HashSet<SpanKey<'a>> {
    let mut written = HashSet::new();
    for module in modules {
        let path = root.join(&module.rel);
        let scope = LazyCell::new(|| Bound::of(&module.tree.body));
        // A function that declares a name `global` can replace it before the decorator runs.
        let keeps = |(name, offset): (&str, u32)| {
            !scope.globals.contains(name) && keeps_body(db, &path, offset)
        };
        let mut bodies = vec![&module.tree.body];
        while let Some(body) = bodies.pop() {
            let classes = body.iter().filter_map(Stmt::as_class_def_stmt);
            bodies.extend(classes.map(|class| &class.body));
            let bound = LazyCell::new(|| Bound::of(body));
            let functions = body.iter().filter_map(Stmt::as_function_def_stmt);
            let spans = functions.map(|func| (name_span(module, func), func));
            let kept = spans.filter(|(span, func)| {
                decorated.contains_key(span)
                    && bound.sole(func.name.as_str(), func.start())
                    && sole_decorator(func).is_some_and(keeps)
            });
            written.extend(kept.map(|(span, _)| span));
        }
    }
    written
}

fn name_span<'a>(module: &'a Module, func: &StmtFunctionDef) -> SpanKey<'a> {
    let name = &func.name;
    (
        module.rel.as_str(),
        name.start().to_usize(),
        name.end().to_usize(),
    )
}

/// The root name of the only decorator, and the offset of the name that it reads last.
fn sole_decorator(func: &StmtFunctionDef) -> Option<(&str, u32)> {
    let [decorator] = func.decorator_list.as_slice() else {
        return None;
    };
    let (root, last) = match &decorator.expression {
        Expr::Name(name) => (name.id.as_str(), name.start()),
        Expr::Attribute(attr) => (plain_name(&attr.value)?, attr.attr.start()),
        _ => return None,
    };
    Some((root, last.to_u32()))
}

/// True when each declaration of the decorator is a `contextlib` one that runs the written body.
fn keeps_body(db: &ProjectDatabase, path: &SystemPath, decorator: u32) -> bool {
    let Ok(file) = system_path_to_file(db, path) else {
        return false;
    };
    let Some(found) = goto_definition(db, db.program_file(file), TyTextSize::new(decorator)) else {
        return false;
    };
    let mut targets = found.value.into_iter().peekable();
    targets.peek().is_some()
        && targets.all(|target| {
            let path = target.file().path(db).as_vendored_path();
            path.is_some_and(|path| path.as_str() == CONTEXTLIB)
                && matches!(
                    &source_text(db, target.file())[target.focus_range()],
                    "contextmanager" | "asynccontextmanager"
                )
        })
}
