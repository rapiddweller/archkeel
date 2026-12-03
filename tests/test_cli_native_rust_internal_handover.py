# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler coverage of an erased callback handed to a known internal function."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, validate
from rust_resolved_support import _forbid, _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize("opaque", [True, False], ids=["erased", "written"])
def test_internal_handover_keeps_the_window_or_the_door(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, opaque: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    target = "_callback" if opaque else "crate::b::hits"
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(
            "#[inline(always)] fn receive(value: fn() -> usize) -> fn() -> usize { value }\n"
            "pub fn forward(_callback: fn() -> usize) -> fn() -> usize {\n"
            f"    receive({target})\n}}\n"
        ),
        rules=(*CRATE_RULES[1:], _forbid("b")),
        components=_parts(),
        type_reach=True,
    )
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--offline"], cwd=root / "crates", check=True
    )
    frame = validate(root)["frame"]
    handovers = [
        row
        for row in frame["rust_indirect_calls"]["windows"]
        if row["site"]["file"] == "crates/app/src/a.rs"
        and row["site"]["line"] == 3
        and "callback_handover" in row["kinds"]
    ]
    if opaque:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
        assert handovers
    else:
        assert not handovers
        assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["rules"]
