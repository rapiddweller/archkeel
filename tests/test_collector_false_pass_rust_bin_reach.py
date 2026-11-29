# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A selected method in a binary target can close a real cycle (AD-1790)."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import repository, rule, statuses, validate
from rustc_dev_support import needs_rustc_dev


@needs_rustc_dev
def test_a_binary_cycle_needs_the_facts_of_the_binary(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "mod caller {}\nmod worker {}\n",
            "crates/app/src/main.rs": "mod caller;\nmod worker;\nfn main() { caller::run(); }\n",
            "crates/app/src/caller.rs": "pub struct Value;\npub fn run() { Value.touch(); }\n",
            "crates/app/src/worker.rs": (
                "use crate::caller::Value;\nimpl Value { pub fn touch(&self) {} }\n"
            ),
        },
        rules=(rule("CYCLE", "no_component_cycles", level="module"),),
        type_reach=True,
    )
    subprocess.run(
        [
            "cargo",
            "run",
            "--offline",
            "--locked",
            "-p",
            "app",
            "--target-dir",
            str(tmp_path / "run"),
        ],
        cwd=root / "crates",
        check=True,
    )
    assert statuses(validate(root, allow_build=False))["CYCLE"] == "UNKNOWN"
    result = validate(root)
    assert statuses(result)["CYCLE"] == "FAIL", result["frame"]["explained"]
