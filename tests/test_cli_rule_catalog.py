# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The release core owns the rule forms that the CLI, schemas and docs expose."""

from pathlib import Path

import pytest
from core_support import release_core  # noqa: F401

from archkeel.cli.core_only import run


def test_rules_prints_short_text_without_a_project(
    release_core: Path,  # noqa: F811
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    assert release_core.is_file()
    monkeypatch.chdir(tmp_path)
    assert run(["rules"]) == 0
    output = capsys.readouterr().out
    assert "allowed_dependency" not in output
    assert "catalog_use" not in output
    assert "forbidden_dependency (" in output
    assert "WINDOWS-ACCEPTED:" in output
    assert "Window diagnoses:" in output and "runtime_selection" in output
