// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::type_shape::{Binding, Unproven};
use ruff_python_ast::Expr;
use std::collections::HashSet;

use super::{Bound, Names};
use crate::survey::binders::Binders;

fn binding_of(source: &str, name: &str) -> Binding {
    let module = crate::test_module(source, 14);
    let binders = Binders::of(&module.tree);
    let bound = Bound::of(&module.tree.body);
    let names = Names::of(
        ("app.probe", &bound),
        &binders,
        &[],
        (&HashSet::new(), &HashSet::new()),
    );
    let expr: Expr = *ruff_python_parser::parse_expression(name)
        .expect("an expression")
        .into_syntax()
        .body;
    names.binding(&expr, &super::Hidden::default())
}

#[test]
fn a_star_import_withholds_every_name_also_a_builtin() {
    let cause = Binding::Unproven {
        cause: Unproven::StarImport,
    };
    assert_eq!(binding_of("from x import *\n", "int"), cause);
    assert_eq!(binding_of("from x import *\nclass A: ...\n", "A"), cause);
}

#[test]
fn a_builtin_is_proven_only_when_nothing_binds_it() {
    let proven = Binding::Builtin {
        target: "int".to_owned(),
    };
    assert_eq!(binding_of("class A: ...\n", "int"), proven);
    assert_eq!(
        binding_of("def f():\n    global int\n    int = 1\n", "int"),
        Binding::Unproven {
            cause: Unproven::NotSole
        }
    );
}

#[test]
fn a_name_that_is_no_builtin_class_is_unbound() {
    assert_eq!(
        binding_of("x = 1\n", "len"),
        Binding::Unproven {
            cause: Unproven::Unbound
        }
    );
}
