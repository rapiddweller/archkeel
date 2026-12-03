# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe the compiler inputs and receipts of real Rust scans."""

import os
import shlex
import shutil
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = [needs_rustc_dev, pytest.mark.skipif(os.name != "posix", reason="Uses a shell shim")]


def _observe_cargo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    trace = tmp_path / "cargo-trace"
    log = shlex.quote(str(trace))
    for program in ("rustup", "cargo"):
        real = shutil.which(program)
        assert real
        shim = bin_dir / program
        shim.write_text(
            "#!/bin/sh\n"
            'case " $* " in\n'
            "  *' metadata '*' --no-deps '*)\n"
            f"    printf 'metadata {program} %s\\n' \"$*\" >> {log} ;;\n"
            "esac\n"
            f'{shlex.quote(real)} "$@" || exit $?\n'
            'if [ "${AK_FACTS_INDIRECT_CALLS:-}" = 1 ]; then\n'
            '  rows=$(grep -hEc \'"k":"door_(bindings|site|unlocated)"\' "$AK_FACTS_DIR"/*.jsonl)\n'
            f"  printf 'linked %s\\n' \"$(echo $rows)\" >> {log}\n"
            "fi\n"
        )
        shim.chmod(0o755)
    monkeypatch.setenv("PATH", f"{bin_dir}{os.pathsep}{os.environ['PATH']}")
    return trace


@pytest.mark.parametrize("configured", [True, False], ids=["descriptor", "windows-only"])
def test_release_door_rows_follow_the_descriptor(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, configured: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    forbidden = rule(
        "RELEASE-DOOR",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        include_type_checking=True,
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "#[cfg(not(debug_assertions))]\n"
            "pub fn only_release() { base_crate::make(); }\n"
            "pub fn apply(f: fn()) { f(); }\n",
        },
        rules=(CRATE_RULES[0], forbidden) if configured else (CRATE_RULES[0],),
        type_reach=configured,
    )
    trace = _observe_cargo(tmp_path, monkeypatch)
    frame = validate(root)["frame"]
    assert frame["rust_indirect_calls"]["complete"], frame["rust_indirect_calls"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    assert any(
        row["site"]["file"] == "crates/app/src/lib.rs" and "fn_pointer" in row["kinds"]
        for row in frame["rust_indirect_calls"]["windows"]
    )
    if configured:
        assert frame["rules"]["RELEASE-DOOR"][1] == "FAIL", frame["rules"]
        assert any(
            frame["locations"][site]["path"] == "crates/app/src/lib.rs"
            and frame["locations"][site]["line"] == 2
            for row in frame["details"]["RELEASE-DOOR"]
            for site in row["evidence"]
        )
    rows = [
        line.split()[1:] for line in trace.read_text().splitlines() if line.startswith("linked ")
    ]
    assert len(rows) == 3 and all(rows)
    assert all(any(int(value) > 0 for value in run) == configured for run in rows), rows
