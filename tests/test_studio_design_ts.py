# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TypeScript tests of the Studio design projections run under pytest."""

from pathlib import Path

import pytest
from ts_runner import TS_TESTS, run_ts_tests, toolchain_missing


@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
def test_design_interface_projection(tmp_path: Path) -> None:
    result = run_ts_tests(TS_TESTS / "design_interface_projection.test.ts", tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr


@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
def test_interface_set_states(tmp_path: Path) -> None:
    result = run_ts_tests(TS_TESTS / "interface_set.test.ts", tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr


@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
def test_workspace_selection_and_stale_replies(tmp_path: Path) -> None:
    result = run_ts_tests(TS_TESTS / "workspace_selection.test.ts", tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr


@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
def test_placement_library_api(tmp_path: Path) -> None:
    result = run_ts_tests(TS_TESTS / "placement_api.test.ts", tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr


@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
@pytest.mark.usefixtures("studio_assets")
def test_design_declared_v6(tmp_path: Path) -> None:
    result = run_ts_tests(TS_TESTS / "design_declared_v6.test.ts", tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr
