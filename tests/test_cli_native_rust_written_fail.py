# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3118: without compiler facts, a written import can show a violation and never gives a PASS."""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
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
