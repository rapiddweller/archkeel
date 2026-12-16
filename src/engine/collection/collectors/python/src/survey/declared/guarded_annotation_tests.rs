// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::survey_version;
use archkeel_facts::ConstructFact;
use archkeel_snapshot::test_tree::Tree;

fn held(source: &str, provider: &str) -> bool {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/page.py", source),
        ("src/app/model.py", provider),
    ]);
    let survey = survey_version(
        &tree,
        (&["src"], "app"),
        false,
        ("3.11.0", &["__future__", "typing"]),
    );
    survey.constructs.iter().any(|row| matches!(row.payload(),
        ConstructFact::UnseenForm(data) if data.owner.starts_with("app.page") && data.construct=="any_annotation"))
}

const GUARD: &str =
    "from typing import TYPE_CHECKING as TC, TypeAlias\nif TC:\n    from .model import Item as T\n";
const FUTURE: &str = "from __future__ import annotations\n";

#[test]
fn a_guarded_import_only_serves_deferred_annotations() {
    for (prefix, site, expected) in [
        (FUTURE, "x: list[T]", false),
        ("", "x: 'list[T]'", false),
        ("", "x: list['T']", true),
        ("", "x: T", true),
        ("", "x: 'T'\ny: T", true),
        (FUTURE, "x: T\nAlias: TypeAlias = list[T]", true),
        (FUTURE, "x: T\nT = opaque()", true),
        (FUTURE, "x: T\nclass Derived(T): pass\ny: Derived", true),
    ] {
        assert_eq!(
            held(&format!("{prefix}{GUARD}{site}"), "class Item: pass"),
            expected,
            "{prefix}{site}"
        );
    }
}

#[test]
fn guarded_imports_need_both_the_guard_and_the_definition() {
    let source = format!("{FUTURE}{GUARD}x: T");
    let qualified =
        "import typing as t\nif t.TYPE_CHECKING:\n    from .model import Item\nx: 'Item'";
    assert!(!held(qualified, "class Item: pass"));
    assert!(held(
        &qualified.replace("if t.", "t.TYPE_CHECKING = True\nif t."),
        "class Item: pass"
    ));
    assert!(held(
        &source.replace("    from .model", "    if flag:\n        from .model"),
        "class Item: pass"
    ));
    for provider in [
        "from typing import Any as Item",
        "class Item(metaclass=M): pass",
        "Item = unknown()",
        "from .page import T as Item",
    ] {
        assert!(held(&source, provider), "{provider}");
    }
    for guard in ["TC = True\nif TC:", "if other:", "if not TC:"] {
        assert!(
            held(&source.replace("if TC:", guard), "class Item: pass"),
            "{guard}"
        );
    }
}
