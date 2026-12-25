# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3121: a written path through `super` depends on the module that provides its next name.

Rustc leaves each `super` segment open. The driver recorded no use for the item after it, so a child
that must not use its parent gave PASS with complete compiler facts.
"""

from __future__ import annotations

import shutil
from pathlib import Path
from typing import Any

import pytest
from rust_repository import APP, component, repository, rule, statuses, validate
from rustc_dev_support import use_worker_facts_cache

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

LIB = "pub mod outer;\npub fn root_fn() {}\n"
OUTER = (
    "use base_crate::make;\npub use base_crate::Kind;\npub mod order;\npub mod side;\n"
    "pub fn helper() {}\npub fn keep() { make() }\npub struct Kept(pub u32);\n"
    "impl Kept { pub fn new() -> Self { Self(1) } }\npub enum E { V }\npub trait Tr { fn t(); }\n"
)
PARENT = "native.app.outer"
ROOT = "native.app"
SIDE = "native.app.outer.side"
BASE = "native.base_crate"
# (name, source of the child, the module that it must not use, verdict)
PLANTS = [
    ("function", "pub fn f() { super::helper() }\n", PARENT, "FAIL"),
    ("type", "pub fn f(_: &super::Kept) {}\n", PARENT, "FAIL"),
    ("import", "use super::helper;\npub fn f() { helper() }\n", PARENT, "FAIL"),
    ("glob import", "use super::*;\npub fn f() { helper() }\n", PARENT, "FAIL"),
    ("path from the crate", "pub fn f() { crate::outer::helper() }\n", PARENT, "FAIL"),
    ("two parents", "pub fn f() { super::super::root_fn() }\n", ROOT, "FAIL"),
    ("item of the crate root", "pub fn f() { crate::root_fn() }\n", ROOT, "FAIL"),
    ("item of a sibling", "pub fn f() { super::side::s() }\n", SIDE, "FAIL"),
    ("no use", "pub fn f() {}\n", PARENT, "PASS"),
    ("super after self", "pub fn f() { self::super::helper() }\n", PARENT, "FAIL"),
    ("tuple constructor", "pub fn f() { let _ = super::Kept(1); }\n", PARENT, "FAIL"),
    ("associated function", "pub fn f() { let _ = super::Kept::new(); }\n", PARENT, "FAIL"),
    ("variant", "pub fn f() { let _ = super::E::V; }\n", PARENT, "FAIL"),
    ("implemented trait", "impl super::Tr for u8 { fn t() {} }\n", PARENT, "FAIL"),
    (
        "macro body",
        "macro_rules! up { () => { super::helper() } }\npub fn f() { up!() }\n",
        PARENT,
        "FAIL",
    ),
    (
        # The inventory has no module row for a module in a function, so the coverage is open.
        "module in a function",
        "pub fn f() { mod inner { pub fn z() { super::super::helper() } } inner::z() }\n",
        PARENT,
        "UNKNOWN",
    ),
    # The parent provides an imported name, as it does for `crate::outer::make()`.
    ("private import of the parent", "pub fn f() { super::make() }\n", PARENT, "FAIL"),
    ("public import of the parent", "pub fn f(_: super::Kind) {}\n", PARENT, "FAIL"),
    ("import through the parent", "use super::make;\npub fn f() { make() }\n", PARENT, "FAIL"),
    ("origin of an import", "use super::make;\npub fn f() { make() }\n", BASE, "FAIL"),
    # An import of the module itself uses that module, also when no code uses the name.
    ("module as a name", "use super as par;\npub fn f() {}\n", PARENT, "FAIL"),
    ("published module", "pub use super as par;\npub fn f() {}\n", PARENT, "FAIL"),
    ("module in a list", "use super::{self as par};\npub fn f() {}\n", PARENT, "FAIL"),
    ("published list", "pub use super::{self as par};\npub fn f() {}\n", PARENT, "FAIL"),
    ("list from the crate", "use crate::outer::{self as par};\npub fn f() {}\n", PARENT, "FAIL"),
    ("module by its path", "use crate::outer as par;\npub fn f() {}\n", PARENT, "FAIL"),
    ("sibling in a list", "use super::side::{self};\npub fn f() {}\n", SIDE, "FAIL"),
    ("crate root", "use crate as top;\npub fn f() {}\n", ROOT, "FAIL"),
    ("own module", "use self::{self as me};\npub fn f() {}\n", PARENT, "PASS"),
    (
        "import of an own item",
        "pub fn x() {}\nuse self::x as y;\npub fn f() { y() }\n",
        PARENT,
        "PASS",
    ),
    # These forms name no item of the parent.
    ("sibling only", "pub fn f() { super::side::s() }\n", PARENT, "PASS"),
    ("own item", "pub fn own() {}\npub fn f() { self::own() }\n", PARENT, "PASS"),
    (
        "own associated item",
        "pub struct S;\nimpl S { fn a() {} pub fn f() { Self::a() } }\n",
        PARENT,
        "PASS",
    ),
    ("visibility", "pub(in super::super) fn v() {}\npub(super) fn w() {}\n", PARENT, "PASS"),
    (
        "child to parent",
        "pub mod kid { pub fn f() { super::own() } }\npub fn own() {}\n",
        PARENT,
        "PASS",
    ),
]


def verdict(root: Path, core: Path, child: str, target: str, lib: str = LIB) -> dict[str, Any]:
    root = repository(
        root,
        core,
        {
            "crates/app/Cargo.toml": APP,
            "crates/app/src/lib.rs": lib,
            "crates/app/src/outer.rs": OUTER,
            "crates/app/src/outer/side.rs": "pub fn s() {}\n",
            "crates/app/src/outer/order.rs": child,
            "crates/base/src/lib.rs": "pub fn make() {}\npub enum Kind { A }\n",
        },
        components=(component("base", "base_crate"), component("app", "app", ("base",))),
        rules=(
            rule(
                "NO-USE",
                "forbidden_dependency",
                source="native.app.outer.order",
                source_match="exact",
                target=target,
                target_match="exact",
                include_type_checking=True,
            ),
        ),
    )
    return validate(root)


@pytest.mark.parametrize(
    ("child", "target", "expected"),
    [plant[1:] for plant in PLANTS],
    ids=[plant[0] for plant in PLANTS],
)
def test_a_path_through_super_depends_on_the_module_that_provides_the_name(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    child: str,
    target: str,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    result = verdict(tmp_path / "super", release_core, child, target)
    assert statuses(result)["NO-USE"] == expected, result["frame"]["explained"]


def test_a_name_that_the_computed_module_does_not_bind_is_unresolved_at_its_place(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`super` in a `macro` item means the parent of the macro, not of the caller."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    lib = (
        f"#![feature(decl_macro)]\n{LIB}pub mod other {{ pub macro up() {{ super::root_fn() }} }}\n"
    )
    child = "\npub fn f() { crate::other::up!() }\n"
    result = verdict(tmp_path / "macro", release_core, child, PARENT, lib)
    assert statuses(result)["NO-USE"] == "UNKNOWN"
    frame = result["frame"]
    [site] = [
        row
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row["rule"] == "NO-USE" and row.get("written_cause") == "unresolved_binding"
    ]
    [place] = [frame["locations"][evidence] for evidence in site["evidence"]]
    # The place is the written path in the body of the macro.
    assert (place["path"], place["line"]) == ("crates/app/src/lib.rs", 4)
