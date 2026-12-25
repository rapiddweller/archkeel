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
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;
use ty_ide::goto_definition;
use ty_project::{ProjectDatabase, SemanticDb};
use ty_text_size::TextSize as TyTextSize;

use super::checks::SpanKey;
use crate::module::Module;
use crate::survey::bound::Bound;

/// The `contextlib` declarations that `ty` contains.
const CONTEXTLIB: &str = "stdlib/contextlib.pyi";

/// The functions of `decorated` that one statement binds and whose only decorator runs their body.
pub(super) fn written_bodies<'a>(
    (db, root): (&ProjectDatabase, &SystemPath),
    modules: &'a [Module],
    classes: &HashMap<SpanKey<'a>, &'a StmtClassDef>,
    decorated: &HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
) -> HashSet<SpanKey<'a>> {
    let top = modules
        .iter()
        .map(|module| (module.rel.as_str(), &module.tree.body));
    let nested = classes
        .iter()
        .map(|(&(rel, _, _), class)| (rel, &class.body));
    let mut written = HashSet::new();
    for (rel, body) in top.chain(nested) {
        let bound = LazyCell::new(|| Bound::of(body));
        written.extend(
            body.iter()
                .filter_map(Stmt::as_function_def_stmt)
                .map(|func| {
                    let name = &func.name;
                    let span = (rel, name.start().to_usize(), name.end().to_usize());
                    (func, span)
                })
                .filter(|(func, span)| {
                    decorated.contains_key(span)
                        && bound.sole(func.name.as_str(), func.start())
                        && sole_decorator(func)
                            .is_some_and(|offset| keeps_body(db, &root.join(rel), offset))
                })
                .map(|(_, span)| span),
        );
    }
    written
}

fn sole_decorator(func: &StmtFunctionDef) -> Option<u32> {
    let [decorator] = func.decorator_list.as_slice() else {
        return None;
    };
    let name = match &decorator.expression {
        Expr::Name(name) => name.start(),
        Expr::Attribute(attr) => attr.attr.start(),
        _ => return None,
    };
    u32::try_from(name.to_usize()).ok()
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
