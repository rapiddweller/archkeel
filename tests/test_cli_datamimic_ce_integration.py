# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the release core against an opt-in DATAMIMIC CE checkout."""

import json
import os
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
    monkeypatch.setenv("TMPDIR", str(tmp_path))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    done = command(release_core, root, "--json", timeout=600)
    result = json.loads(done.stdout)
    assert "refusal" not in result, (result, done.stderr)
    assert done.returncode == result["exit_code"]
    frame = result["frame"]
    verification = frame["verification"]
    rules = {rule["id"]: rule for rule in verification["rules"]}
    assert "CE-REQUIRES" in rules
    assert verification["evaluated_rules_count"] > 0
    assert verification["evaluated_rules_count"] == sum(verification["counts"].values())
    for finding in verification["findings"]:
        assert rules[finding["rule"]]["status"] == "FAIL", finding
    for window in verification["windows"]:
        if window["open"]:
            assert rules[window["rule"]]["status"] != "PASS", window
