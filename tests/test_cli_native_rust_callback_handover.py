# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260: an outside callee can run a closure handed to it."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, claims, repository, validate
from rust_resolved_support import _forbid, _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize("outside", [True, False], ids=["library", "local"])
def test_closure_handover(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, outside: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    call = "Option::Some(()).map(|_| 1);" if outside else "invoke(|| 1);"
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(
            f"pub fn run() {{ {call} }}\nfn invoke(f: impl FnOnce() -> u8) {{ f(); }}\n"
            "#[derive(Debug)] pub struct Pair(pub u8, pub u8);\n"
        ),
        components=_parts(),
        rules=(*CRATE_RULES[1:], _forbid("b")),
        type_reach=True,
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    result = validate(root)
    frame = result["frame"]
    assert "rust_indirect_calls" in frame, claims(result)
    windows = frame["rust_indirect_calls"]["windows"]
    assert not any(
        row["site"]["file"] == "crates/app/src/a.rs" and row["site"]["line"] == 3 for row in windows
    ), windows
    handovers = [row for row in windows if "callback_handover" in row["kinds"]]
    assert bool(handovers) == outside, frame["rust_indirect_calls"]
    if outside:
        assert handovers[0]["site"]["file"] == "crates/app/src/a.rs"
        assert handovers[0]["site"]["line"] == 1
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
