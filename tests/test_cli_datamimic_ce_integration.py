# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the release core against an opt-in DATAMIMIC CE checkout."""

import json
import os
import subprocess
from pathlib import Path

import pytest
from test_cli_core_only_scan import command


@pytest.mark.skipif(
    not os.environ.get("ARCHKEEL_DATAMIMIC_CE_ROOT"),
    reason="set ARCHKEEL_DATAMIMIC_CE_ROOT to a DATAMIMIC CE checkout",
)
def test_datamimic_ce_contract(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = Path(os.environ["ARCHKEEL_DATAMIMIC_CE_ROOT"]).resolve()
    assert root.is_dir()
    monkeypatch.setenv("TMPDIR", str(tmp_path))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    monkeypatch.setenv("GIT_OPTIONAL_LOCKS", "0")

    def git_snapshot() -> tuple[bytes, bytes]:
        return (
            subprocess.check_output(
                ["git", "-C", str(root), "status", "--porcelain=v1", "--ignored"]
            ),
            subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"]),
        )

    before = git_snapshot()
    done = command(release_core, root, "--json", timeout=600)
    assert git_snapshot() == before
    result = json.loads(done.stdout)
    assert "refusal" not in result, (result, done.stderr)
    assert done.returncode == result["exit_code"]
    frame = result["frame"]
    verification = frame["verification"]
    rules = {rule["id"]: rule for rule in verification["rules"]}
    # DATAMIMIC CE declares CE-REQUIRES in its root .archkeel.json.
    assert "CE-REQUIRES" in rules
    assert verification["evaluated_rules_count"] > 0
    assert verification["evaluated_rules_count"] == sum(verification["counts"].values())
    assert sum(verification["counts"][key] for key in ("PASS", "CONDITIONAL_PASS", "FAIL")) > 0
    for finding in verification["findings"]:
        assert rules[finding["rule"]]["status"] == "FAIL", finding
    for window in verification["windows"]:
        if window["open"]:
            assert rules[window["rule"]]["status"] != "PASS", window
