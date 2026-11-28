// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The walk of a text that Python evaluates as an annotation. This file only adds a method to `Walk`.

use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::ExprStringLiteral;
use ruff_text_size::Ranged;

use crate::parse::Unread;

impl super::Walk<'_> {
    pub(super) fn evaluated(&mut self, string: &ExprStringLiteral) {
        let first = self.found.len();
        // The text runs in the global names of its module: no fact of the real tree applies to it.
        let outer = (
            std::mem::take(&mut self.proof),
            std::mem::take(&mut self.reads),
            std::mem::take(&mut self.locals),
        );
        match super::annotation::parsed(string) {
            Ok(code) => self.visit_expr(&code),
            // CPython can evaluate a text that the parser bound refuses: a gap, never nothing.
            Err(Unread::Bound) => self.push_text(super::DYNAMIC, "annotation", string),
            Err(Unread::Syntax) => {}
        }
        (self.proof, self.reads, self.locals) = outer;
        for site in &mut self.found[first..] {
            site.range = string.range();
        }
    }
}
