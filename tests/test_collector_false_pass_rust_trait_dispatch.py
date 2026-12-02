# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written trait operations and external bindings under AD-2190 and AD-2490."""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import runtime_statuses as statuses
from rust_orphan_plants import OPEN_TRAIT_FORMS, OPEN_VALUE_FORMS
from rust_repository import (
    APP,
    BASE,
    CRATE_RULES,
    repository,
    rule,
    validate,
)

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

NO_A_TO_B = rule(
    "NO-A-TO-B",
    "forbidden_dependency",
    source="native.app.a",
    target="native.app.b",
    include_type_checking=True,
)

LIB = "mod a;\nmod b;\nmod c;\n"
MAKE = "pub fn make() -> crate::b::Y {\n    crate::b::Y\n}\n"


def _form(impl: str, caller: str) -> dict[str, str]:
    return {"lib.rs": LIB, "b.rs": f"pub struct Y;\n{impl}", "c.rs": MAKE, "a.rs": caller}


FORMS: dict[str, dict[str, str]] = {
    "Deref through *": _form(
        "impl std::ops::Deref for Y {\n    type Target = u8;\n"
        "    fn deref(&self) -> &u8 {\n        &1\n    }\n}\n",
        "pub fn f() -> u8 {\n    *crate::c::make()\n}\n",
    ),
    "Index through []": _form(
        "impl std::ops::Index<usize> for Y {\n    type Output = u8;\n"
        "    fn index(&self, _i: usize) -> &u8 {\n        &1\n    }\n}\n",
        "pub fn f() -> u8 {\n    crate::c::make()[0]\n}\n",
    ),
}
CONTROLS: dict[str, dict[str, str]] = {
    "a does not reach b": _form(
        "impl std::fmt::Display for Y {\n    fn fmt(&self, _f: &mut std::fmt::Formatter) "
        "-> std::fmt::Result {\n        Ok(())\n    }\n}\n",
        "pub fn f() -> u8 {\n    1\n}\n",
    ),
    "the impl holds only an associated type": {
        **_form(
            "pub trait K {\n    type T;\n}\nimpl K for Y {\n    type T = u8;\n}\n",
            "pub fn f() {\n    let _y = crate::c::make();\n}\n",
        ),
    },
}
VENDOR = {
    "vendor/trait-ext/Cargo.toml": '[package]\nname = "trait-ext"\nversion = "0.0.0"\n'
    'edition = "2021"\n[workspace]\n',
    "vendor/trait-ext/src/lib.rs": "pub trait T {\n    fn m(&self) -> u8;\n}\n",
}
GLOB = {
    "crates/app/Cargo.toml": APP + 'trait-ext = { path = "../../vendor/trait-ext" }\n',
    "crates/app/src/lib.rs": LIB,
    "crates/app/src/a.rs": "use trait_ext::*;\npub fn f() -> u8 {\n    crate::c::make().m()\n}\n",
    "crates/app/src/b.rs": "pub struct Y;\nimpl trait_ext::T for Y {\n"
    "    fn m(&self) -> u8 {\n        1\n    }\n}\n",
    "crates/app/src/c.rs": MAKE,
    **VENDOR,
}


def _rustc_accepts(root: Path) -> None:
    env = {**os.environ, "CARGO_TARGET_DIR": str(root.parent / "target")}
    manifest = root / "crates/Cargo.toml"
    command = ["cargo", "check", "--quiet", "--offline", "--manifest-path", str(manifest)]
    done = subprocess.run(command, capture_output=True, text=True, env=env, check=False)
    assert done.returncode == 0, done.stderr


def _scan(tmp_path: Path, core: Path, files: dict[str, str]) -> dict[str, Any]:
    root = repository(
        tmp_path / "repo", core, files, rules=(*CRATE_RULES, NO_A_TO_B), type_reach=True
    )
    _rustc_accepts(root)
    return validate(root)["frame"]


def _app(files: dict[str, str]) -> dict[str, str]:
    return {f"crates/app/src/{name}": text for name, text in files.items()}


@pytest.mark.parametrize("name", list(FORMS))
def test_an_implicit_call_through_another_module_never_passes(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    frame = _scan(tmp_path, release_core, _app(FORMS[name]))
    assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["explained"]


def test_a_foreign_trait_that_a_glob_brings_in_never_passes(
    tmp_path: Path, release_core: Path
) -> None:
    frame = _scan(tmp_path, release_core, GLOB)
    assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["explained"]


@pytest.mark.parametrize("name", list(CONTROLS))
def test_a_module_that_cannot_run_the_impl_keeps_its_verdict(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    frame = _scan(tmp_path, release_core, _app(CONTROLS[name]))
    assert frame["rules"]["NO-A-TO-B"][1] == "PASS", frame["explained"]


OPERATIONS = {
    name: files
    for name, files in {**OPEN_VALUE_FORMS, **OPEN_TRAIT_FORMS}.items()
    if name
    not in {
        "Drop",
        "Display",
        "into() into a sink of c",
        "a generic bound on the trait",
        "for",
        "?",
        "impl Trait",
        "dyn",
    }
}


@pytest.mark.parametrize("name", list(OPERATIONS))
def test_rustc_accepts_each_dispatch_form_of_the_audit(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    frame = _scan(tmp_path, release_core, _app(OPERATIONS[name]))
    assert frame["rules"]["NO-A-TO-B"][1] in {"FAIL", "UNKNOWN"}, frame["explained"]


def test_a_dyn_call_keeps_its_window_where_the_target_is_unknown(
    tmp_path: Path, release_core: Path
) -> None:
    frame = _scan(tmp_path, release_core, _app(OPEN_VALUE_FORMS["dyn"]))
    assert frame["rules"]["NO-A-TO-B"][1] == "PASS", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    windows = frame["rust_indirect_calls"]["windows"]
    assert any(
        row["site"]["file"] == "crates/app/src/a.rs"
        and row["site"]["line"] == 2
        and "virtual" in row["kinds"]
        for row in windows
    ), windows


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        pytest.param(
            "pub fn f() -> u8 { trait_ext::T::m(&crate::c::make()) }\n",
            {"FAIL"},
            id="direct",
        ),
        pytest.param(
            "macro_rules! to_u8 { ($path:path) => { $path(&crate::c::make()) }; }\n"
            "pub fn f() -> u8 { to_u8!(trait_ext::T::m) }\n",
            {"FAIL", "UNKNOWN"},
            id="opaque-macro",
        ),
    ],
)
def test_a_lexical_external_path_never_passes(
    tmp_path: Path, release_core: Path, source: str, expected: set[str]
) -> None:
    files = {**GLOB, "crates/app/src/a.rs": source}
    scope = rule(
        "NO-EXTERNAL-IN-A",
        "external_dependency_scope",
        dependency="trait_ext",
        exact_sources=["native.app.b", "native.app.cargo_toml"],
    )
    root = repository(
        tmp_path / "repo", release_core, files, rules=(*CRATE_RULES, scope), type_reach=True
    )
    _rustc_accepts(root)
    assert statuses(validate(root))["NO-EXTERNAL-IN-A"] in expected


def test_an_internal_dispatch_does_not_add_a_lexical_external_path(
    tmp_path: Path, release_core: Path
) -> None:
    files = {
        **GLOB,
        "crates/app/src/a.rs": "pub fn f() { drop(crate::c::make()); }\n",
        "crates/app/src/b.rs": GLOB["crates/app/src/b.rs"]
        + "impl Drop for Y { fn drop(&mut self) {} }\n",
    }
    package = rule(
        "NO-EXTERNAL-IN-A",
        "external_dependency_scope",
        dependency="trait_ext",
        exact_sources=["native.app.b", "native.app.cargo_toml"],
    )
    complete = rule("EXTERNALS-DECLARED", "complete_external_scope", source="native")
    local = rule(
        "NO-LOCAL-IN-A",
        "external_dependency_scope",
        dependency="native.app.b",
        exact_sources=["native.app", "native.app.c", "native.app.b"],
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        rules=(*CRATE_RULES, package, complete, local),
        type_reach=True,
    )
    _rustc_accepts(root)
    verdicts = statuses(validate(root))
    assert verdicts["NO-EXTERNAL-IN-A"] == "PASS"
    assert verdicts["EXTERNALS-DECLARED"] == "PASS"
    assert verdicts["NO-LOCAL-IN-A"] == "PASS"


REEXPORT_CALL = "pub fn run() -> u32 { base_crate::Token::origin() }\n"
UNUSED_REEXPORT = "macro_rules! unused { () => { base_crate::Token::origin() }; }\n"


# AD-1048: in the two `VACUOUS` plants no import names `cc`, so the rule examined nothing: the
# verdict was PASS before and is UNKNOWN now, and the unread package gap is not the cause.
@pytest.mark.parametrize(
    ("bridge", "app", "direct", "answer", "expected"),
    [
        ("pub use foreign::Token;", REEXPORT_CALL, False, 42, "UNKNOWN"),
        ("pub use foreign::Token;", UNUSED_REEXPORT + REEXPORT_CALL, False, 42, "UNKNOWN"),
        ("pub use foreign::Token;", REEXPORT_CALL + UNUSED_REEXPORT, False, 42, "UNKNOWN"),
        (
            "pub use foreign::Token;",
            UNUSED_REEXPORT + "pub fn run() -> u32 { 0 }\n",
            False,
            0,
            "VACUOUS",
        ),
        (
            "pub struct Token; impl Token { pub fn origin() -> u32 { 42 } }",
            REEXPORT_CALL,
            False,
            42,
            "VACUOUS",
        ),
        ("pub use foreign::Token;", REEXPORT_CALL.replace("base_crate", "cc"), True, 42, "FAIL"),
    ],
    ids=[
        "foreign-reexport",
        "template-first",
        "template-last",
        "template-only",
        "local-definition",
        "direct-import",
    ],
)
def test_an_external_reexport_can_name_an_unread_package(
    tmp_path: Path,
    release_core: Path,
    bridge: str,
    app: str,
    direct: bool,
    answer: int,
    expected: str,
) -> None:
    cc = BASE.replace('"base-crate"', '"cc"') + "[workspace]\n"
    foreign = BASE.replace('"base-crate"', '"foreign"') + "[workspace]\n"
    files = {
        "crates/base/Cargo.toml": BASE
        + '[dependencies]\nforeign = { path = "../../vendor/foreign" }\n',
        "crates/base/src/lib.rs": bridge,
        "crates/app/src/lib.rs": app,
        "crates/app/src/main.rs": f"fn main() {{ assert_eq!(app::run(), {answer}); }}\n",
        "vendor/foreign/Cargo.toml": foreign + '[dependencies]\ncc = { path = "../cc" }\n',
        "vendor/foreign/src/lib.rs": "pub use cc::Token;\n",
        "vendor/cc/Cargo.toml": cc,
        "vendor/cc/src/lib.rs": "pub struct Token; impl Token { pub fn origin() -> u32 { 42 } }\n",
    }
    if direct:
        files["crates/app/Cargo.toml"] = APP + 'cc = { path = "../../vendor/cc" }\n'
    scope = rule(
        "NO-CC",
        "external_dependency_scope",
        dependency="cc",
        exact_sources=["native.app.cargo_toml"],
    )
    root = repository(tmp_path / "repo", release_core, files, rules=(scope,), type_reach=True)
    command = [
        "cargo",
        "run",
        "--quiet",
        "--offline",
        "--package",
        "app",
        "--manifest-path",
        str(root / "crates/Cargo.toml"),
    ]
    env = {**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "target")}
    done = subprocess.run(command, capture_output=True, text=True, env=env, check=False)
    assert done.returncode == 0, done.stderr
    result = validate(root)
    assert statuses(result)["NO-CC"] == ("UNKNOWN" if expected == "VACUOUS" else expected)
    gaps = result["frame"]["collection_gaps"]
    unread = [gap for gap in gaps if "unread package foreign" in gap["reason"]]
    if expected == "UNKNOWN":
        assert len(unread) == 1
        assert unread[0]["subjects"] == ["native.app"]
        [site] = unread[0]["evidence"]
        at = result["frame"]["locations"][site]
        assert at["path"] == "crates/app/src/lib.rs"
        assert app.splitlines()[at["line"] - 1] == REEXPORT_CALL.rstrip()
    else:
        assert not unread
