// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The key reads of `sys.modules` and `sys.path` that are no import-system site (AD-2087): a
//! single membership test and the iterable of a loop. Their keys and items are texts, so no use
//! hands out a module object or changes the import state.

use ruff_python_ast::{CmpOp, Expr, ExprCompare};

use super::state::Walk;

/// The import tables whose keys or items are texts.
const KEYED: [&str; 2] = ["modules", "path"];

impl Walk<'_> {
    /// `sys.modules` or `sys.path` through the name `sys` that only one module-scope `import sys`
    /// binds. An alias stays a site. An async loop calls `__aiter__`, so it is no key read.
    pub(super) fn key_read(&self, iterable: &Expr, is_async: bool) -> bool {
        let Expr::Attribute(node) = iterable else {
            return false;
        };
        let Expr::Name(root) = &*node.value else {
            return false;
        };
        let id = root.id.as_str();
        !is_async
            && id == "sys"
            && KEYED.contains(&node.attr.as_str())
            && !self.local(id)
            && self.origins(id) == ["sys"]
            && self.sole_import(id)
    }

    /// `x in sys.modules` or `x not in sys.path` with one operator. The walk still visits the left
    /// operand. A chained compare hands the table to the next operand.
    pub(super) fn key_membership(&self, compare: &ExprCompare) -> bool {
        let ([op], [_, right]) = (&*compare.ops, &*compare.operands) else {
            return false;
        };
        matches!(op, CmpOp::In | CmpOp::NotIn) && self.key_read(right, false)
    }
}
