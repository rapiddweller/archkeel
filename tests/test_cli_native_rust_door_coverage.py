# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A Rust door rule cannot use the syntax graph as a compiler receipt."""

import subprocess
from pathlib import Path

from rust_repository import component, repository, rule, validate


def test_missing_compiler_receipt_withholds_both_door_rules(
    tmp_path: Path, release_core: Path
) -> None:
    parts = (
        {**component("base", "base_crate"), "public": ["native.base_crate:make"]},
        component("app", "app", ("base",)),
    )
    rules = (rule("REQUIRES", "complete_requires"), rule("INTERFACE", "interface_boundary"))
    root = repository(
        tmp_path / "repo", release_core, components=parts, rules=rules, type_reach=False
    )
    subprocess.run(
        [
            "cargo",
            "check",
            "--offline",
            "--locked",
            "--manifest-path",
            str(root / "crates/Cargo.toml"),
        ],
        check=True,
        capture_output=True,
    )
    frame = validate(root, allow_build=False)["frame"]
    for name in ("REQUIRES", "INTERFACE"):
        assert frame["rules"][name][1] == "UNKNOWN", frame["explained"]
        assert "Missing Rust written site coverage" in str(frame["explained"][name])
        assert not frame.get("rule_windows", {}).get(name, {}).get("ids")
