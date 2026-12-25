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
        source="native.app",
        source_match="prefix",
        target="native.base_crate",
        target_match="prefix",
        include_type_checking=True,
    ),
    rule("REQUIRES", "complete_requires"),
    rule(
        "SIBLINGS",
        "sibling_isolation",
        members=["native.app", "native.base_crate"],
        include_type_checking=True,
    ),
)
SHADOW = "mod base_crate { pub fn make() {} }"
# (name, source of the crate `app`, whether the written import is proven)
PLANTS = [
    ("import", "use base_crate::make;\npub fn f() { make() }\n", True),
    ("path", "pub fn f() { base_crate::make() }\n", True),
    ("absolute path", "pub fn f() { ::base_crate::make() }\n", True),
    ("no use", "pub fn f() {}\n", False),
    ("re-export", "pub use base_crate::make;\n", False),
    ("conditional import", "#[cfg(windows)]\nuse base_crate::make;\n", False),
    ("conditional file", "#![cfg(windows)]\nuse base_crate::make;\n", False),
    ("macro body", "macro_rules! m { () => { base_crate::make() } }\npub fn f() { m!() }\n", False),
    ("macro argument", "pub fn f() { stringify!(base_crate::make()); }\n", False),
    (
        "module of that name from a glob",
        f"pub mod p {{ pub {SHADOW} }}\nuse p::*;\npub fn f() {{ base_crate::make() }}\n",
        False,
    ),
    (
        "module of that name from a macro",
        f"macro_rules! d {{ () => {{ {SHADOW} }} }}\nd!();\npub fn f() {{ base_crate::make() }}\n",
        False,
    ),
]


@pytest.mark.parametrize(("app", "proven"), [p[1:] for p in PLANTS], ids=[p[0] for p in PLANTS])
@pytest.mark.parametrize("granted", [False, True])
def test_a_written_import_can_only_fail_without_compiler_facts(
    tmp_path: Path, core_binary: Path, app: str, proven: bool, granted: bool
) -> None:
    parts = (
        component("base", "base_crate"),
        component("app", "app", ("base",) if granted else ()),
    )
    root = repository(tmp_path, core_binary, {"crates/app/src/lib.rs": app}, parts, RULES)
    verdict = "FAIL" if proven else "UNKNOWN"
    # A grant names an operation, and only the compiler binds the used item: no verdict.
    requires = "UNKNOWN" if granted else verdict
    found = statuses(validate(root, allow_build=False))
    assert [found[name] for name in ("NO-USE", "REQUIRES", "SIBLINGS")] == [
        verdict,
        requires,
        verdict,
    ]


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
