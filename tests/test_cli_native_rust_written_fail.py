# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3118: without compiler facts, a written import can show a violation and never gives a PASS."""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import component, repository, rule, statuses, validate

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="the core reads Cargo")

RULES = (
    rule(
        "NO-USE",
        "forbidden_dependency",
        source="native.app.a",
        source_match="prefix",
        target="native.app.b",
        target_match="prefix",
        include_type_checking=True,
    ),
    rule("REQUIRES", "complete_requires"),
    rule(
        "SIBLINGS",
        "sibling_isolation",
        members=["native.app.a", "native.app.b"],
        include_type_checking=True,
    ),
)
# (name, source of the module `a`, whether the written import of `b` is proven)
PLANTS = [
    ("import", "use crate::b::make;\npub fn f() { make() }\n", True),
    ("path", "pub fn f() { crate::b::make() }\n", True),
    ("path through the parent", "pub fn f() { super::b::make() }\n", True),
    ("no use", "pub fn f() {}\n", False),
    ("re-export", "pub use crate::b::make;\n", False),
    ("conditional import", "#[cfg(windows)]\nuse crate::b::make;\n", False),
    ("conditional file", "#![cfg(windows)]\nuse crate::b::make;\n", False),
    ("macro body", "macro_rules! m { () => { crate::b::make() } }\npub fn f() { m!() }\n", False),
    ("macro argument", "pub fn f() { stringify!(crate::b::make()); }\n", False),
]


@pytest.mark.parametrize(("source", "proven"), [p[1:] for p in PLANTS], ids=[p[0] for p in PLANTS])
@pytest.mark.parametrize("granted", [False, True])
def test_a_written_import_can_only_fail_without_compiler_facts(
    tmp_path: Path, core_binary: Path, source: str, proven: bool, granted: bool
) -> None:
    files = {
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n",
        "crates/app/src/a.rs": source,
        "crates/app/src/b.rs": "pub fn make() {}\n",
    }
    parts = (
        {**component("b", "app.b"), "public": ["native.app.b:make"]},
        component("a", "app.a", ("b",) if granted else ()),
    )
    root = repository(tmp_path, core_binary, files, parts, RULES)
    verdict = "FAIL" if proven else "UNKNOWN"
    # A grant names an operation, and only the compiler binds the used item: no verdict.
    requires = "UNKNOWN" if granted else verdict
    found = statuses(validate(root, allow_build=False))
    assert [found[name] for name in ("NO-USE", "REQUIRES", "SIBLINGS")] == [
        verdict,
        requires,
        verdict,
    ]


X = "pub mod x { pub fn make() {} pub mod y { pub fn make() {} } }\n"
GATE = '#[cfg(feature = "x")]\n'
USE = '#[cfg(not(feature = "x"))]\npub use crate::c::x;\n'
# (name, source of the module `a`, source of the module `b`, the verdict of the ban of `b`)
INLINE = [
    ("plain", "pub fn f() { crate::b::x::make() }\n", X, "FAIL"),
    ("plain nested", "pub fn f() { crate::b::x::y::make() }\n", X, "FAIL"),
    ("cfg", "pub fn f() { crate::b::x::make() }\n", GATE + X + USE, "UNKNOWN"),
    ("cfg, use of the module", "use crate::b::x;\n", GATE + X + USE, "UNKNOWN"),
    ("cfg, use of the item", "use crate::b::x::make;\n", GATE + X + USE, "UNKNOWN"),
    ("cfg, glob", "use crate::b::x::*;\n", GATE + X + USE, "UNKNOWN"),
    ("cfg, super", "pub fn f() { super::b::x::make() }\n", GATE + X + USE, "UNKNOWN"),
    ("cfg without another x", "pub fn f() { crate::b::x::make() }\n", GATE + X, "UNKNOWN"),
    ("outer cfg", "pub fn f() { crate::b::x::y::make() }\n", GATE + X + USE, "UNKNOWN"),
    (
        "inner cfg",
        "pub fn f() { crate::b::x::y::make() }\n",
        X.replace("pub mod y", '#[cfg(feature = "x")] pub mod y'),
        "UNKNOWN",
    ),
    (
        "cfg_attr",
        "pub fn f() { crate::b::x::make() }\n",
        '#[cfg_attr(windows, cfg(feature = "x"))]\n' + X,
        "UNKNOWN",
    ),
    ("source in cfg", GATE + "mod s { pub fn f() { crate::b::make() } }\n", X, "UNKNOWN"),
]


@pytest.mark.parametrize(("a", "b", "verdict"), [p[1:] for p in INLINE], ids=[p[0] for p in INLINE])
def test_a_conditional_inline_module_proves_no_path(
    tmp_path: Path, core_binary: Path, a: str, b: str, verdict: str
) -> None:
    """In another build, a `use` can bind the name of the removed module (review of #3143)."""
    files = {
        "crates/app/Cargo.toml": '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n'
        "[features]\nx = []\n",
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\n",
        "crates/app/src/a.rs": a,
        "crates/app/src/b.rs": b + "pub fn make() {}\n",
        "crates/app/src/c.rs": X,
    }
    parts = (component("b", "app.b"), component("a", "app.a"))
    root = repository(tmp_path, core_binary, files, parts, RULES)
    assert statuses(validate(root, allow_build=False))["NO-USE"] == verdict


# (name, the `mod` line in `lib.rs`, other files, the path in `a`)
NO_FRAME = [
    ("loaded twice", '#[path = "b/mod.rs"]\npub mod d;\n', {}, "crate::d::make()"),
    ("outside the crate", '#[path = "../../shared.rs"]\npub mod d;\n', {}, "crate::d::make()"),
    ("not UTF-8", "pub mod d;\n", {"crates/app/src/d.rs": "NOT UTF-8"}, "crate::d::make()"),
    (
        "two files",
        "pub mod d;\n",
        {"crates/app/src/d.rs": "", "crates/app/src/d/mod.rs": ""},
        "crate::d::make()",
    ),
    ("missing", "pub mod d;\n", {}, "crate::d::make()"),
    (
        "in an inline module",
        'pub mod x {\n#[path = "../b/mod.rs"]\npub mod d;\n}\n',
        {},
        "crate::x::d::make()",
    ),
]


@pytest.mark.parametrize(
    ("line", "extra", "path"), [p[1:] for p in NO_FRAME], ids=[p[0] for p in NO_FRAME]
)
def test_a_module_that_the_scan_does_not_know_proves_no_path(
    tmp_path: Path, core_binary: Path, line: str, extra: dict[str, str], path: str
) -> None:
    """The edge stops at the crate root, which the path does not name (review of #3143)."""
    files = {
        "crates/shared.rs": "pub fn make() {}\n",
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n" + line,
        "crates/app/src/a.rs": f"pub fn f() {{ {path} }}\n",
        "crates/app/src/b/mod.rs": "pub fn make() {}\n",
        **extra,
    }
    parts = (
        {**component("b", "app.b"), "public": ["native.app.b:make"]},
        component("a", "app.a", ("b",)),
        component("app", "app"),
    )
    root = repository(tmp_path, core_binary, files, parts, (rule("REQUIRES", "complete_requires"),))
    if "NOT UTF-8" in extra.values():
        (root / "crates/app/src/d.rs").write_bytes(b"pub fn make() {} // \xff\n")
        commit_tree(root)
    assert statuses(validate(root, allow_build=False))["REQUIRES"] == "UNKNOWN"


def test_a_written_import_from_another_crate_gives_no_verdict(
    tmp_path: Path, core_binary: Path
) -> None:
    """The first name can mean another crate, for example through `[lib] name` (review of #3143)."""
    rules = (
        rule(
            "NO-USE",
            "forbidden_dependency",
            source="native.app",
            source_match="prefix",
            target="native.base_crate",
            target_match="prefix",
            include_type_checking=True,
        ),
        rule("REQUIRES", "complete_requires"),
    )
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(tmp_path, core_binary, components=parts, rules=rules)
    found = statuses(validate(root, allow_build=False))
    assert (found["NO-USE"], found["REQUIRES"]) == ("UNKNOWN", "UNKNOWN")


@pytest.mark.parametrize(("back", "verdict"), [("super::a::f()", "FAIL"), ("", "UNKNOWN")])
def test_written_imports_close_a_cycle_without_compiler_facts(
    tmp_path: Path, core_binary: Path, back: str, verdict: str
) -> None:
    files = {
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n",
        "crates/app/src/a.rs": "pub fn f() { crate::b::g() }\n",
        "crates/app/src/b.rs": f"pub fn g() {{ {back} }}\n",
    }
    cycles = (rule("CYCLES", "no_component_cycles", level="module"),)
    root = repository(tmp_path, core_binary, files, rules=cycles)
    assert statuses(validate(root, allow_build=False))["CYCLES"] == verdict
