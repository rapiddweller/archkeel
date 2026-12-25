# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3118: without compiler facts, a written import can show a violation and never gives a PASS."""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

import pytest
from rust_repository import APP, component, repository, rule, statuses, validate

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
    # A generic parameter or a macro can give the first name of a path in code (review of #3143).
    ("path", "pub fn f() { base_crate::make() }\n", False),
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


USE = "use base_crate::make;\npub fn f() { make() }\n"
TRAIT = "pub trait M { type Q; fn make(); }\n#[allow(non_camel_case_types)]\n"
E2015, E2018, E2024 = (APP.replace("2021", year) for year in ("2015", "2018", "2024"))
NO_EDITION = APP.replace('edition = "2021"\n', "")
MID = '[package]\nname = "mid"\nversion = "0.0.0"\nedition = "2021"\n'
MID += '[dependencies]\nbase-crate = { path = "../base" }\n'
# (name, manifest of `app`, start of its `lib.rs`, its `a.rs`, whether the import is proven).
# `cargo check` accepts each plant.
FIRST_NAMES = [
    ("use", APP, "", USE, True),
    ("use, 2018", E2018, "", USE, True),
    ("use, 2024", E2024, "", USE, True),
    ("use in a function", APP, "", "pub fn f() { use base_crate::make; make() }\n", True),
    # Rust takes the dependency here. The rule stays strict: any such name in the root is no proof.
    ("module of that name in the root", APP, SHADOW, USE, False),
    ("2015: module of the root", E2015, SHADOW, USE, False),
    ("no edition: module of the root", NO_EDITION, SHADOW, USE, False),
    ("2015: absolute path", E2015, SHADOW, "pub fn f() { ::base_crate::make() }\n", False),
    ("2015: conditional module", E2015, f"#[cfg(unix)]\n{SHADOW}", USE, False),
    (
        "2015: module from a glob",
        E2015,
        f"mod p {{ pub {SHADOW} }}\nuse p::*;",
        USE,
        False,
    ),
    (
        "2015: module from a macro",
        E2015,
        f"macro_rules! d {{ () => {{ {SHADOW} }} }}\nd!();",
        USE,
        False,
    ),
    ("crate alias in the root", APP, "extern crate mid as base_crate;", USE, False),
    (
        "crate alias in the root, absolute path",
        APP,
        "extern crate mid as base_crate;",
        "pub fn f() { ::base_crate::make() }\n",
        False,
    ),
    (
        "conditional crate alias in the root",
        APP,
        "#[cfg(unix)]\nextern crate mid as base_crate;",
        USE,
        False,
    ),
    (
        "sysroot alias in the root",
        APP,
        "extern crate core as base_crate;",
        "use base_crate::mem::drop;\npub fn f() { drop(1) }\n",
        False,
    ),
    (
        "own crate alias in the root",
        APP,
        "extern crate self as base_crate;\npub fn make() {}",
        USE,
        False,
    ),
    ("module in the file", APP, "", f"#[cfg(unix)]\n{SHADOW}\n{USE}", False),
    ("raw name of a module", APP, "", SHADOW.replace("base", "r#base") + f"\n{USE}", False),
    ("module in a block", APP, "", f"pub fn f() {{ {SHADOW} {{ {USE[:21]} make() }} }}\n", False),
    ("rename in the file", APP, "", f"use mid as base_crate;\n{USE}", False),
    (
        "generic of a function",
        APP,
        "",
        f"{TRAIT}pub fn f<base_crate: M>() {{ base_crate::make() }}\n",
        False,
    ),
    (
        "generic of an impl",
        APP,
        "",
        f"{TRAIT}pub struct S<T>(T);\n#[allow(non_camel_case_types)]\n"
        "impl<base_crate: M> S<base_crate> { pub fn g(_: base_crate::Q) { base_crate::make() } }\n",
        False,
    ),
    (
        "macro with a name of std",
        APP,
        "",
        f"macro_rules! println {{ () => {{ {SHADOW} }} }}\nprintln!();\n"
        "pub fn f() { base_crate::make() }\n",
        False,
    ),
    (
        "crate through a re-export",
        APP,
        "",
        "use mid::base_crate::make;\npub fn f() { make() }\n",
        False,
    ),
    ("path through a re-export", APP, "", "pub fn f() { mid::base_crate::make() }\n", False),
]


@pytest.mark.parametrize(
    ("manifest", "lib", "source", "proven"),
    [p[1:] for p in FIRST_NAMES],
    ids=[p[0] for p in FIRST_NAMES],
)
def test_the_first_name_of_an_import_from_another_crate_must_mean_the_dependency(
    tmp_path: Path, core_binary: Path, manifest: str, lib: str, source: str, proven: bool
) -> None:
    files = {
        "crates/Cargo.toml": '[workspace]\nmembers = ["base", "app", "mid"]\n',
        "crates/mid/Cargo.toml": MID,
        "crates/mid/src/lib.rs": "pub use base_crate;\npub fn make() {}\n",
        "crates/app/Cargo.toml": f'{manifest}mid = {{ path = "../mid" }}\n',
        "crates/app/src/lib.rs": f"{lib}\npub mod a;\n",
        "crates/app/src/a.rs": source,
    }
    root = repository(tmp_path, core_binary, files, rules=RULES[:1])
    checked = subprocess.run(
        ["cargo", "check", "-q", "--offline", "-p", "app"],
        cwd=root / "crates",
        env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "check")},
        capture_output=True,
        text=True,
        check=False,
    )
    assert checked.returncode == 0, checked.stderr
    found = statuses(validate(root, allow_build=False))["NO-USE"]
    assert found == ("FAIL" if proven else "UNKNOWN")
