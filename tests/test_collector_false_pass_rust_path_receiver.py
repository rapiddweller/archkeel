# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""A qualified inherent call must expose its implementation module (part of #880)."""

from __future__ import annotations

import subprocess
from pathlib import Path
from typing import Any

from rust_repository import CRATE_RULES, repository, rule, validate

FORBID = rule(
    "NO-APP-TO-IMPL",
    "forbidden_dependency",
    source="native.app",
    target="native.base_crate.implementation",
    include_type_checking=True,
)


def test_rust_uses_an_inherent_function_before_a_trait_function(tmp_path: Path) -> None:
    source = tmp_path / "precedence.rs"
    source.write_text(
        "struct S; trait T { fn m() -> u8; } "
        "impl T for S { fn m() -> u8 { 1 } } "
        "impl S { fn m() -> u8 { 2 } } "
        "fn main() { assert_eq!(S::m(), 2); assert_eq!(<S as T>::m(), 1); }\n"
    )
    binary = tmp_path / "precedence"
    built = subprocess.run(
        ["rustc", "--edition=2021", str(source), "-o", str(binary)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert built.returncode == 0, built.stderr
    ran = subprocess.run([str(binary)], capture_output=True, text=True, check=False)
    assert ran.returncode == 0, ran.stderr


def _plant(
    root: Path,
    binary: Path,
    caller: str,
    base_source: str = "pub struct S;\nmod implementation;\n",
    implementation: str = "impl crate::S { pub fn m() -> u8 { 2 } }\n",
) -> dict[str, Any]:
    sources = {
        "crates/base/src/lib.rs": base_source,
        "crates/base/src/implementation.rs": implementation,
        "crates/app/src/lib.rs": caller,
    }
    repository(root, binary, sources, rules=(*CRATE_RULES, FORBID))
    base = root / "libbase_crate.rlib"
    for command in (
        [
            "rustc",
            "--edition=2021",
            "--crate-type=lib",
            "--crate-name=base_crate",
            "crates/base/src/lib.rs",
            "-o",
            str(base),
        ],
        [
            "rustc",
            "--edition=2021",
            "--crate-type=lib",
            "--crate-name=app",
            "crates/app/src/lib.rs",
            "--extern",
            f"base_crate={base}",
            "-o",
            str(root / "libapp.rlib"),
        ],
    ):
        result = subprocess.run(command, cwd=root, capture_output=True, text=True, check=False)
        assert result.returncode == 0, result.stderr
    return validate(root)
