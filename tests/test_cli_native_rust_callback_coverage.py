# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A compiled callback is evidence of a written use, not evidence of full coverage."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, rule, validate
from rust_resolved_support import _forbid, _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize("callback", ["crate::b::hits", "|| crate::b::hits()"])
def test_observed_generic_instances_do_not_close_the_callback_site(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, callback: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(
            "#[inline(never)] pub fn invoke<F: FnOnce() -> usize>(callback: F) -> usize {\n"
            "    callback()\n}\n"
            f"pub fn run() {{ std::hint::black_box(invoke({callback})); }}\n"
        ),
        components=_parts(),
        rules=(
            *CRATE_RULES[1:],
            _forbid("b"),
            rule("MODULE-CYCLE", "no_component_cycles", level="module"),
            {**_forbid("b"), "id": "NO-S-EXEC", "target_symbol": "S"},
            {**_forbid("b"), "id": "NO-S", "target_symbol": "S", "source_symbol_only": True},
            {**_forbid("b"), "id": "NO-HITS", "target_symbol": "hits", "source_symbol_only": True},
        ),
    )
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--offline"], cwd=root / "crates", check=True
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["rules"]
    assert frame["rules"]["NO-HITS"][1] == "FAIL", frame["rules"]
    assert frame["rules"]["MODULE-CYCLE"][1] == "UNKNOWN", frame["rules"]
    assert frame["rules"]["NO-S-EXEC"][1] == "UNKNOWN", frame["rules"]
    assert frame["rules"]["NO-S"][1] == "PASS", frame["rules"]
    held = {
        row["rule"]
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row.get("written_cause") == "generic_or_virtual"
        for site in row["evidence"]
        if frame["locations"][site]["path"] == "crates/app/src/a/mod.rs"
        and frame["locations"][site]["line"] == 2
    }
    assert {"REQUIRES", "MODULE-CYCLE", "NO-S-EXEC"} <= held
    assert "NO-S" not in held
