// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What one module declares, for the writer of the declarations and the writer of the sites.

use std::collections::HashSet;

use archkeel_facts::{Record, SymbolFact};
use ruff_python_ast::{Expr, StmtFunctionDef};

/// A function or method with a record: the scope of its sites (AD-520).
pub(crate) struct Source<'m> {
    pub node: &'m StmtFunctionDef,
    pub qualname: String,
    pub id: String,
    pub is_method: bool,
    /// Names hidden by the class body or by the callable's type parameters.
    pub annotation_hidden: HashSet<String>,
    /// The `__slots__` entries of the class of a method; `None` when the body computes them, and
    /// empty for a function (#1523).
    pub slots: Option<HashSet<String>>,
}

/// Sole annotated fields retained until imports are resolved across modules.
pub(super) struct ClassFields<'m> {
    pub owner: String,
    pub hidden: HashSet<String>,
    pub annotations: Vec<(&'m str, &'m Expr)>,
}

/// What one module declares: its records and the sources of its sites.
#[derive(Default)]
pub(crate) struct Found<'m> {
    /// The index of the module in the survey.
    pub index: usize,
    pub records: Vec<Record<SymbolFact>>,
    pub sources: Vec<Source<'m>>,
    pub(super) fields: Vec<ClassFields<'m>>,
}
