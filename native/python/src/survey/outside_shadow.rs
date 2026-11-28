// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shadow rule of the typed reads of an outside script (AD-1211, AD-1610): nothing beside the
//! script can run in place of a module that its imports or its reads run.

use std::collections::HashSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::Expr;

use super::sites::text_of;
use crate::module::Module;

/// The first part of each text written in the file: a package that a typed read names.
fn named(module: &Module) -> HashSet<String> {
    struct Texts(HashSet<String>);
    impl<'a> Visitor<'a> for Texts {
        fn visit_expr(&mut self, expr: &'a Expr) {
            if let Some(text) = text_of(expr) {
                self.0
                    .insert(text.split('.').next().unwrap_or_default().to_owned());
            }
            visitor::walk_expr(self, expr);
        }
    }
    let mut walk = Texts(HashSet::new());
    walk.visit_body(&module.tree.body);
    walk.0
}

/// True when nothing beside the script can shadow a module that its imports and typed reads run.
/// The script directory comes first on `sys.path`: a `csv.py` there runs when `importlib.metadata`
/// imports `csv`, and a package there with the name of a text of the file runs when `files` or
/// `find_spec` names it (AD-1211, class rule). `beside` holds the names of the entries of the
/// directory of the file and of the repository root, the file itself included.
pub(super) fn shadow_free(
    module: &Module,
    beside: &HashSet<String>,
    stdlib: &HashSet<&str>,
) -> bool {
    let texts = named(module);
    beside
        .iter()
        .all(|name| !stdlib.contains(name.as_str()) && !texts.contains(name))
}
