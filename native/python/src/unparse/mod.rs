// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `ast.unparse` of one expression, as `_Unparser` of the Python in the request writes it, and
//! `source.annotation_text` (AD-377).
//!
//! The Python unparser recurses once for each nested expression and stops with `RecursionError`
//! from about 158 levels (a dict), and the Python collector does not catch it. This writer stops
//! at `MAX_DEPTH` levels with `Failure::Deep`, so it never needs more stack than the parse.

use archkeel_facts::pyminor::PyMinor;
use ruff_python_ast::Expr;

mod expr;
mod ftext;
mod hazard;
pub(crate) mod literal;
mod outcome;
mod writer;

#[cfg(any(test, feature = "dump"))]
pub(crate) use hazard::{replaced, string_failure};
use outcome::Prec;
#[cfg(any(test, feature = "dump"))]
pub(crate) use outcome::TextFailure;
use outcome::TextFailure as Failure;
#[cfg(any(test, feature = "dump"))]
pub(crate) use outcome::MAX_DEPTH;
use writer::Writer;

/// `ast.unparse(expr)` in the Python of `minor`. `source` is the text of the module after
/// `source::newlines`.
pub(crate) fn unparse(expr: &Expr, minor: PyMinor, source: &str) -> Result<String, Failure> {
    let mut writer = Writer::new(minor, source, false);
    Writer::expr(&mut writer, expr, Prec::Test)?;
    Ok(writer.out)
}

#[cfg(any(test, feature = "dump"))]
/// `annotation_text`: the name of a `Name`, `None` without an expression or for `ValueError`.
pub(crate) fn annotation_text(
    expr: Option<&Expr>,
    minor: PyMinor,
    source: &str,
) -> Result<Option<String>, Failure> {
    let Some(expr) = expr else {
        return Ok(None);
    };
    if let Expr::Name(name) = expr {
        return Ok(Some(name.id.to_string()));
    }
    match unparse(expr, minor, source) {
        Ok(text) => Ok(Some(text)),
        Err(Failure::Invalid) => Ok(None),
        Err(failure) => Err(failure),
    }
}

#[cfg(test)]
#[path = "unparse_tests.rs"]
mod tests;
